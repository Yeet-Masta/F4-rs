//! What the player tells companions to do: `f4_gameplay::player::controls::commanding` against the game.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    mem,
};

use f4_ai::packages::choose::CommandKind;
use f4_core::random::Random;
use f4_gameplay::player::controls::{
    commanding::{Commanding, Companion, Companions, HealSettings, Order, Person, Target, TargetKind},
    sending::{Ground, Hit, SendSettings, Sight},
    sneaking::{Posture, SneakDeed},
};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;
use slotmap::{Key, KeyData};

const PLAYER: usize = 0x1_45aa_4388;
/// The handle of nobody.
const NOBODY: usize = 0x1_438c_ce04;
/// How many objects there are. 0 is the player, 1 to 3 are others, and 4 is a thing.
const OBJECTS: usize = 5;

/// How things are. Answers come from `random`, in the same order on both sides.
#[derive(Clone)]
struct Scene {
    random: Random,
    is_active: [bool; OBJECTS],
    is_gone: [bool; OBJECTS],
    would_do: [bool; OBJECTS],
    follows_command: bool,
    has_stimpak: bool,
    command: Option<CommandKind>,
    orders: Vec<Order>,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static MADE: Cell<[usize; OBJECTS]> = const { Cell::new([0; OBJECTS]) };
}

fn with<R>(change: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| change(scene.as_mut().expect("there is a scene")))
}

fn actor(index: usize) -> ActorKey {
    KeyData::from_ffi(index as u64 | 1 << 32).into()
}

fn index(key: impl Key) -> usize {
    (key.data().as_ffi() & 0xffff_ffff) as usize
}

fn index_of(object: usize) -> usize {
    MADE.get().iter().position(|&other| other == object).expect("a known object")
}

fn get<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the game gives one of its objects, which has this field.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

fn write<T>(place: *mut T, value: T) -> *mut T {
    // SAFETY: the game passes a place for a value of this kind.
    unsafe { place.write_unaligned(value) };
    place
}

fn chance(random: &mut Random, part: f32) -> bool {
    random.between(0.0, 1.0) < part
}

fn kind_number(kind: Option<CommandKind>) -> u32 {
    kind.map_or(0, CommandKind::number)
}

impl Companions for Scene {
    fn is_active(&self, actor: ActorKey) -> bool {
        self.is_active[index(actor)]
    }

    fn command(&self, _: Option<ActorKey>, _: Option<ReferenceKey>) -> Option<CommandKind> {
        self.command
    }

    fn is_gone(&self, target: ReferenceKey) -> bool {
        self.is_gone[index(target)]
    }

    fn would_do(&self, _: ActorKey, target: ReferenceKey) -> bool {
        self.would_do[index(target)]
    }

    fn follows_command(&self, _: ActorKey) -> bool {
        self.follows_command
    }

    fn has_stimpak(&self, _: ActorKey) -> bool {
        self.has_stimpak
    }

    fn act(&mut self, order: Order) -> bool {
        self.orders.push(order);
        matches!(order, Order::Say(..) | Order::PlayHealing(_)) && chance(&mut self.random, 0.4)
    }
}

/// What the game calls.
mod calls {
    use super::*;

    pub const WORK: usize = 0x11;
    pub const POWER_ARMOR: usize = 0x12;
    const STIMPAK: usize = 0x13;

    fn act(order: Order) -> bool {
        with(|scene| scene.act(order))
    }

    fn who(object: usize) -> ActorKey {
        actor(index_of(object))
    }

    /// Whom a pointer that counts is for.
    fn pointed(place: *const usize) -> ActorKey {
        // SAFETY: the game passes its pointer.
        who(unsafe { *place })
    }

    pub extern "win64" fn resolve(handle: *const u32, place: *mut usize) -> *mut usize {
        // SAFETY: the game passes a handle.
        let handle = unsafe { *handle } as usize;
        let object = if handle == 0 { 0 } else { MADE.get()[handle] };
        if object != 0 {
            // SAFETY: one of our objects, which has its count there.
            unsafe { *((object + 0x28) as *mut u32) += 1 };
        }
        write(place, object)
    }

    pub extern "win64" fn handle_of(object: usize, place: *mut u32) -> *mut u32 {
        write(place, index_of(object) as u32)
    }

    pub extern "win64" fn make_handle(place: *mut u32, object: usize) -> *mut u32 {
        write(place, index_of(object) as u32)
    }

    // What the player can tell somebody.

    thread_local! {
        pub static TARGET: Cell<(Target, Option<Companion>)> = Cell::default();
    }

    fn person() -> Person {
        match TARGET.get().0.kind {
            TargetKind::Person(person) => person,
            other => panic!("{other:?}"),
        }
    }

    pub extern "win64" fn has_keyword(_: usize, keyword: usize) -> bool {
        let target = TARGET.get().0;
        match keyword {
            WORK => target.gives_work,
            POWER_ARMOR => target.kind == TargetKind::PowerArmor,
            other => panic!("{other}"),
        }
    }

    pub extern "win64" fn power_armor() -> usize {
        POWER_ARMOR
    }

    pub extern "win64" fn is_close() -> bool {
        TARGET.get().0.is_close
    }

    pub extern "win64" fn does_favors() -> bool {
        person().does_favors
    }

    /// Where the game has all values of people.
    pub extern "win64" fn values() -> usize {
        MADE.get()[0]
    }

    pub extern "win64" fn waits() -> f32 {
        if person().waits { 1.0 } else { 0.0 }
    }

    pub extern "win64" fn follows(_: usize, leader: usize) -> bool {
        assert_eq!(leader, MADE.get()[0]);
        person().follows && person().is_hostile
    }

    /// Who does not follow the player still does what followers do, every other time.
    pub extern "win64" fn package_of_followers() -> usize {
        usize::from(person().follows)
    }

    pub extern "win64" fn package() -> usize {
        1
    }

    pub extern "win64" fn is_dead() -> bool {
        person().is_dead
    }

    pub extern "win64" fn is_hostile(_: usize, player: usize) -> bool {
        assert_eq!(player, MADE.get()[0]);
        person().is_hostile
    }

    pub extern "win64" fn has_free_seat() -> bool {
        person().has_free_seat
    }

    pub extern "win64" fn can_be_healed() -> bool {
        person().can_be_healed
    }

    // What follows.

    pub extern "win64" fn left(place: *const usize) {
        act(Order::TellLeft(pointed(place)));
    }

    pub extern "win64" fn entered(place: *const usize) {
        act(Order::TellEntered(pointed(place)));
    }

    pub extern "win64" fn is_active(object: usize) -> bool {
        with(|scene| scene.is_active[index_of(object)])
    }

    pub extern "win64" fn choose_package(object: usize, is_now: bool, resets: bool) {
        assert!(is_now && !resets);
        act(Order::ChoosePackage(who(object)));
    }

    pub extern "win64" fn check_ignores_fights(_: usize, object: usize) {
        act(Order::CheckIgnoresFights(who(object)));
    }

    pub extern "win64" fn attend(object: usize) {
        act(Order::Attend(who(object)));
    }

    pub extern "win64" fn drop_found(object: usize) {
        act(Order::DropFound(who(object)));
    }

    pub extern "win64" fn picked_changed() {
        act(Order::TellPickedChanged);
    }

    pub extern "win64" fn show(source: usize) {
        act(Order::Show(CommandKind::from_number(get(source, 8))));
    }

    pub extern "win64" fn considered() -> u32 {
        with(|scene| kind_number(scene.command))
    }

    pub extern "win64" fn stop_talking(object: usize, is_at_once: bool) {
        assert!(index_of(object) == 0 && !is_at_once);
        act(Order::StopTalking);
    }

    #[expect(clippy::too_many_arguments, reason = "the game's function has them")]
    pub extern "win64" fn greet(
        _: usize,
        object: usize,
        group: u32,
        line: u32,
        to: usize,
        _: usize,
        _: bool,
        _: bool,
        is_forced: bool,
    ) -> bool {
        let who = who(object);
        if group == 4 {
            assert!(is_forced && index_of(to) == 0);
            return act(match line {
                0x13 => Order::Agree(who),
                0x14 => Order::Refuse(who),
                other => panic!("{other}"),
            });
        }
        assert!(group == 1 && !is_forced && index(who) == 0);
        let kind = CommandKind::from_number(get(object, 0xb28));
        // Nobody has words of their own for going somewhere, for riding, and for nothing.
        let expected = match kind {
            None | Some(CommandKind::Move | CommandKind::Ride) => 6,
            Some(CommandKind::Call) => 4,
            Some(CommandKind::Follow) => 5,
            Some(CommandKind::Attack) => 7,
            Some(CommandKind::Inspect) => 8,
            Some(CommandKind::Retrieve) => 9,
            Some(CommandKind::Stay) => 10,
            Some(CommandKind::Release) => 11,
            Some(CommandKind::Heal) => 14,
            Some(CommandKind::Assign) => 15,
            Some(CommandKind::Enter) => 16,
        };
        assert_eq!(line, expected);
        act(Order::Say(kind, (to != 0).then(|| actor(index_of(to)))))
    }

    pub extern "win64" fn given(companion: *const usize, target: *const usize, kind: u32) {
        // SAFETY: the game passes its pointer.
        let target = if unsafe { *target } == 0 { None } else { Some(pointed(target).into()) };
        act(Order::TellGiven { companion: pointed(companion), target, kind: CommandKind::from_number(kind) });
    }

    pub extern "win64" fn stop_command(process: usize, is_on: bool) {
        assert!(!is_on);
        act(Order::StopCommand(actor(get(process, 8))));
    }

    pub extern "win64" fn refusal(target: usize) -> u32 {
        u32::from(!with(|scene| scene.would_do[index_of(target)]))
    }

    pub extern "win64" fn begin(companion: usize, target: usize, kind: u32) {
        act(Order::Begin {
            companion: who(companion),
            target: who(target).into(),
            kind: CommandKind::from_number(kind),
        });
    }

    pub extern "win64" fn uses(target: *const usize, user: *const usize) {
        assert_eq!(pointed(target), pointed(user));
        act(Order::Use(pointed(target)));
    }

    pub extern "win64" fn set_action(player: usize, action: u32) {
        assert_eq!((index_of(player), action), (0, 2));
    }

    pub extern "win64" fn set_action_target(player: usize, target: usize) {
        assert_eq!(index_of(player), 0);
        assert_eq!(with(|scene| scene.orders.last().copied()), Some(Order::Use(who(target))));
    }

    pub extern "win64" fn follows_command() -> bool {
        with(|scene| scene.follows_command)
    }

    pub extern "win64" fn set_healing(process: usize, kind: u32) {
        assert_eq!(get::<usize>(process, 8), 0);
        assert!(matches!(kind, 0 | 9));
        act(Order::SetHealing(kind == 9));
    }

    pub extern "win64" fn stimpak() -> usize {
        STIMPAK
    }

    thread_local! {
        static IS_REMOVED: Cell<bool> = const { Cell::new(false) };
    }

    pub extern "win64" fn remove(object: usize, place: *mut u32, what: usize) -> *mut u32 {
        assert_eq!((index_of(object), get::<usize>(what, 0x20)), (0, STIMPAK));
        IS_REMOVED.set(true);
        place
    }

    pub extern "win64" fn add(object: usize, what: usize, _: usize, count: u32) {
        assert!(IS_REMOVED.take() && what == STIMPAK && count == 1);
        act(Order::GiveStimpak(who(object)));
    }

    pub extern "win64" fn play_healing(_: usize, player: usize, _: u32, _: usize, target: usize) -> bool {
        assert_eq!(index_of(player), 0);
        act(Order::PlayHealing(who(target)))
    }

    pub extern "win64" fn healed(place: *const usize) {
        act(Order::TellHealed(pointed(place)));
    }

    pub extern "win64" fn has_stimpak() -> bool {
        with(|scene| scene.has_stimpak)
    }

    pub extern "win64" fn no_instance(place: *mut [usize; 2]) {
        write(place, [0; 2]);
    }

    pub extern "win64" fn take(_: usize, object: usize) {
        act(Order::TakeStimpak(who(object)));
    }

    pub extern "win64" fn get_up_after(process: usize, seconds: f32) {
        act(Order::GetUpAfter(actor(get(process, 8)), seconds));
    }
}

/// Runs `action` while the game calls these functions instead of its own.
///
/// Their signatures have to be those of the original, or leave out arguments that are not needed.
fn with_replaced(game: &mut Game, replaced: &[(usize, *const c_void)], action: impl FnOnce(&Game)) {
    /// The start of each function, which is put back also if `action` panics.
    struct Starts(Vec<(usize, [u8; 16])>);
    impl Drop for Starts {
        fn drop(&mut self) {
            for &(address, start) in &self.0 {
                // SAFETY: the image is writable, and this is what was there.
                unsafe { (address as *mut [u8; 16]).write_unaligned(start) };
            }
        }
    }

    // SAFETY: all of these are addresses of functions.
    let start = |&(address, _): &(usize, _)| (address, unsafe { (address as *const [u8; 16]).read_unaligned() });
    let _starts = Starts(replaced.iter().map(start).collect());
    for &(address, function) in replaced {
        // SAFETY: see above.
        unsafe { game.replace(address, function) };
    }
    action(game);
}

/// The player, the others and a thing, and what they think with.
struct Made {
    objects: [Box<Memory>; OBJECTS],
    thoughts: [Box<Memory>; OBJECTS],
    base: Box<Memory>,
    _processes: [Box<Memory>; OBJECTS],
}

fn make_objects(game: &Game) -> Made {
    let leak = |functions: [*const c_void; 0x110]| Box::leak(Box::new(functions)).as_ptr().addr();
    let mut functions = [nothing as *const c_void; 0x110];
    functions[0x308 / 8] = calls::stop_talking as *const c_void;
    functions[0x368 / 8] = calls::remove as *const c_void;
    functions[0x3d0 / 8] = calls::add as *const c_void;
    functions[0x600 / 8] = calls::is_dead as *const c_void;
    functions[0x7f0 / 8] = calls::is_active as *const c_void;
    functions[0x800 / 8] = calls::attend as *const c_void;
    let functions = leak(functions);
    let keywords = leak([calls::has_keyword as *const c_void; 0x110]);
    let values = leak([calls::waits as *const c_void; 0x110]);

    let base = Memory::new();
    let thoughts: [Box<Memory>; OBJECTS] = std::array::from_fn(|_| Memory::new());
    let processes: [Box<Memory>; OBJECTS] = std::array::from_fn(|index| {
        let mut process = Memory::new();
        process.set(8, index);
        process.set(0x10, thoughts[index].address());
        process
    });
    let objects: [Box<Memory>; OBJECTS] = std::array::from_fn(|index| {
        let mut object = Memory::new();
        object.set(0, functions);
        // Nobody lets go of it for the last time.
        object.set(0x28, 0x10_0200u32);
        object.set(0x50, keywords);
        object.set(0x58, values);
        object.set(0xe0, base.address());
        object.set(0x300, processes[index].address());
        object
    });
    MADE.set(std::array::from_fn(|index| objects[index].address()));
    // SAFETY: the game keeps the address of each there, a keyword, and the handle of nobody.
    unsafe {
        *game.global::<usize>(PLAYER) = objects[0].address();
        *game.global::<usize>(0x1_459d_72a8) = calls::WORK;
        *game.global::<u32>(NOBODY) = 0;
        *game.global::<usize>(0x1_458d_42c0) = 1;
    }
    Made { objects, thoughts, base, _processes: processes }
}

/// What kind of thing the number of a form's type is for.
fn kind_of(number: u8) -> TargetKind {
    match number {
        0x1b | 0x29 => TargetKind::Usable,
        0x20 | 0x2a | 0x37 => TargetKind::Fixed,
        0x1d..=0x1f | 0x21..=0x23 | 0x2b | 0x2c | 0x30 | 0x32 | 0x33 => TargetKind::Takeable,
        _ => TargetKind::Other,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn companions_are_told_the_same() {
    use calls::*;

    /// The type of somebody, which is asked for apart.
    const SOMEBODY: u8 = 0x2d;

    let replaced: [(usize, *const c_void); 11] = [
        (0x1_401e_29d0, power_armor as *const c_void),
        (0x1_40eb_71f0, is_close as *const c_void),
        (0x1_40da_74b0, does_favors as *const c_void),
        (0x1_4006_b1f0, values as *const c_void),
        (0x1_40da_6f10, follows as *const c_void),
        (0x1_40da_4320, nothing as *const c_void),
        (0x1_405b_3950, package_of_followers as *const c_void),
        (0x1_40d7_f840, package as *const c_void),
        (0x1_40d9_06e0, is_hostile as *const c_void),
        (0x1_40e0_fa30, has_free_seat as *const c_void),
        (0x1_40ca_55d0, can_be_healed as *const c_void),
    ];
    let mut game = game();
    with_replaced(&mut game, &replaced, |game| {
        let mut made = make_objects(game);
        // SAFETY: the signature of this function.
        let evaluate: extern "win64" fn(usize, usize, usize) -> u32 = unsafe { game.function(0x1_40eb_6490) };
        let mut random = Random::new(31);
        let mut seen = [0; 13];
        for case in 0..100_000 {
            let number = random.between(0x19 as f32, 0x3a as f32) as u8;
            let mut is = |part| chance(&mut random, part);
            let companion = is(0.8).then(|| Companion { gets_work: is(0.3), is_down: is(0.15), is_commanded: is(0.1) });
            let person = Person {
                is_companion: companion.is_some() && is(0.4),
                does_favors: is(0.5),
                has_command: is(0.7),
                waits: is(0.4),
                follows: is(0.5),
                is_down: is(0.2),
                can_be_healed: is(0.6),
                is_dead: is(0.2),
                is_hostile: is(0.3),
                has_free_seat: is(0.4),
            };
            let kind = match number {
                _ if is(0.05) => TargetKind::Nothing,
                _ if is(0.5) => TargetKind::Person(person),
                SOMEBODY => TargetKind::Person(person),
                number => match kind_of(number) {
                    TargetKind::Fixed if is(0.3) => TargetKind::PowerArmor,
                    kind => kind,
                },
            };
            let target = Target { kind, is_close: is(0.4), gives_work: is(0.5) };
            let is_commanded = is(0.1);
            TARGET.set((target, companion));

            // The companion is 1, and the target 2, unless they are the same.
            let same = matches!(kind, TargetKind::Person(Person { is_companion: true, .. }));
            let aimed = if same { 1 } else { 2 };
            // Companions and people are down in two ways.
            let down = |is_down: bool| if is_down { (7 + case % 2) << 17 } else { (case % 7) << 17 };
            let is_person = matches!(kind, TargetKind::Person(_));
            let companion_now = companion.unwrap_or_default();
            made.base.set(0x1a, if is_person { SOMEBODY } else { number });
            made.objects[1].set(0x130, down(companion_now.is_down));
            made.objects[1].set(0x43c, u32::from(companion_now.is_commanded) << 31);
            if !same {
                made.objects[2].set(0x43c, u32::from(is_person && person.has_free_seat) << 1);
                made.objects[2].set(0x130, down(person.is_down));
            } else if person.is_down {
                made.objects[1].set(0x130, down(true));
            }
            made.objects[aimed].set(0x1a, if is_person { 0x41u8 } else { 0x40 });
            made.objects[0].set(0x43c, u32::from(is_commanded) << 31);
            made.thoughts[1].set(0x576, companion_now.gets_work);
            made.thoughts[aimed].set(0x575, person.has_command);

            let waiting = if companion.is_some() { made.objects[1].address() } else { 0 };
            let object = if kind == TargetKind::Nothing { 0 } else { made.objects[aimed].address() };
            let original = evaluate(made.objects[0].address(), waiting, object);
            let ours = kind_number(target.command(companion.as_ref(), is_commanded));
            assert_eq!(ours, original, "case {case}: {target:?}, {companion:?}, {is_commanded}");
            seen[ours as usize] += 1;
        }
        // Nobody is told to be released this way.
        let missing: Vec<_> = (0..13).filter(|&kind| seen[kind] < 50).collect();
        assert_eq!(missing, [CommandKind::Release.number() as usize], "{seen:?}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_follows_from_commands() {
    use calls::*;

    let replaced: [(usize, *const c_void); 33] = [
        (0x1_4002_3740, resolve as *const c_void),
        (0x1_4000_ac90, resolve as *const c_void),
        (0x1_4041_1410, handle_of as *const c_void),
        (0x1_4002_29c0, make_handle as *const c_void),
        (0x1_4002_44d0, nothing as *const c_void),
        (0x1_4043_5340, left as *const c_void),
        (0x1_4043_5280, entered as *const c_void),
        (0x1_40d7_f980, choose_package as *const c_void),
        (0x1_40e2_b950, check_ignores_fights as *const c_void),
        (0x1_40d8_a6d0, drop_found as *const c_void),
        (0x1_4016_4320, picked_changed as *const c_void),
        (0x1_40de_9150, show as *const c_void),
        (0x1_40eb_6490, considered as *const c_void),
        (0x1_40e3_a4d0, greet as *const c_void),
        (0x1_4043_5400, given as *const c_void),
        (0x1_40e3_9090, stop_command as *const c_void),
        (0x1_4040_cf00, refusal as *const c_void),
        (0x1_40d8_1f50, begin as *const c_void),
        (0x1_4043_4960, uses as *const c_void),
        (0x1_403f_91b0, set_action as *const c_void),
        (0x1_403f_92b0, set_action_target as *const c_void),
        (0x1_40e3_9070, follows_command as *const c_void),
        (0x1_40e3_b0d0, set_healing as *const c_void),
        (0x1_40ca_58f0, stimpak as *const c_void),
        (0x1_41b1_0d00, nothing as *const c_void),
        (0x1_41b1_1be0, nothing as *const c_void),
        (0x1_41b1_0fc0, nothing as *const c_void),
        (0x1_40e3_52d0, play_healing as *const c_void),
        (0x1_4043_85e0, healed as *const c_void),
        (0x1_40ca_57c0, has_stimpak as *const c_void),
        (0x1_402f_7b50, no_instance as *const c_void),
        (0x1_40e1_bcd0, take as *const c_void),
        (0x1_40e2_a1e0, get_up_after as *const c_void),
    ];
    let mut game = game();
    let settings: HealSettings = game.settings(0);
    with_replaced(&mut game, &replaced, |game| {
        let mut made = make_objects(game);
        // SAFETY: the signatures of these functions.
        let (choose, consider, say, begin_healing, finish_healing) = unsafe {
            (
                game.function::<extern "win64" fn(usize, usize)>(0x1_40eb_5da0),
                game.function::<extern "win64" fn(usize, usize)>(0x1_40eb_63a0),
                game.function::<extern "win64" fn(usize)>(0x1_40eb_6050),
                game.function::<extern "win64" fn(usize, usize)>(0x1_40eb_9ff0),
                game.function::<extern "win64" fn(usize) -> bool>(0x1_40eb_a170),
            )
        };
        // The HUD was told already that there is no command.
        made.objects[0].set(0xb2c, true);
        let mut ours = Commanding::default();
        let mut random = Random::new(32);
        let mut seen = HashSet::new();
        for case in 0..60_000 {
            let mut some = |part| chance(&mut random, part);
            let scene = Scene {
                random: Random::new(case),
                is_active: std::array::from_fn(|_| some(0.6)),
                is_gone: std::array::from_fn(|_| some(0.2)),
                would_do: std::array::from_fn(|_| some(0.6)),
                follows_command: some(0.5),
                has_stimpak: some(0.5),
                command: CommandKind::from_number(random.between(0.0, 12.99) as u32),
                orders: Vec::new(),
            };
            let other = random.between(0.0, 3.99) as usize;
            let target = random.between(0.0, 4.99) as usize;
            for (object, &is_gone) in made.objects.iter_mut().zip(&scene.is_gone) {
                object.set(0x18, if is_gone { 0x10u8 } else { 0xef });
            }
            let mut world = scene.clone();
            SCENE.set(Some(scene));
            let address = |index: usize| if index == 0 { 0 } else { MADE.get()[index] };
            let player = MADE.get()[0];
            match random.between(0.0, 5.99) as u32 {
                0 => {
                    ours.choose((other != 0).then(|| actor(other)), &mut world);
                    choose(player, address(other));
                }
                1 => {
                    ours.consider(None, &mut world);
                    consider(player, 0);
                }
                2 if other != 0 => {
                    ours.begin_healing(actor(other), &mut world, &settings);
                    begin_healing(player, address(other));
                }
                3 if ours.companion.is_some() => {
                    assert_eq!(ours.finish_healing(&mut world, &settings), finish_healing(player));
                }
                4 if ours.companion.is_some() => {
                    // The controls set what it is about beside that.
                    ours.target = (target != 0).then(|| actor(target).into());
                    made.objects[0].set(0xd28, address(target));
                }
                _ => {
                    ours.say(&mut world);
                    say(player);
                }
            }
            let original = with(|scene| mem::take(&mut scene.orders));
            assert_eq!(world.orders, original, "case {case}: {ours:?}");
            seen.extend(original.iter().map(mem::discriminant));
            let player = &made.objects[0];
            assert_eq!(player.get::<u32>(0xb1c), ours.companion.map_or(0, index) as u32, "case {case}");
            assert_eq!(player.get::<u32>(0xb28), kind_number(ours.kind), "case {case}");
            assert_eq!(player.get::<usize>(0xd28), ours.target.map_or(0, |key| address(index(key))), "case {case}");
        }
        assert_eq!(seen.len(), 22, "every kind of order is given");
    });
}

/// Something that is asked or done on the way to a place.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Ray(Vec3, Vec3, f32),
    OnMesh(Hit, [f32; 2]),
    HasRoom(Hit, f32),
    RoomNear(Hit, [f32; 2]),
    Mark(Hit),
    Refuse,
}

/// The answers for a place, and what was asked for them.
#[derive(Debug, Default)]
struct Land {
    hit: Option<Hit>,
    on_mesh: Option<Vec3>,
    has_room: bool,
    room_near: Option<Vec3>,
    has_mark: bool,
    steps: RefCell<Vec<Step>>,
}

impl Ground for Land {
    fn ray(&self, from: Vec3, direction: Vec3, length: f32) -> Option<Hit> {
        self.steps.borrow_mut().push(Step::Ray(from, direction, length));
        self.hit
    }

    fn on_mesh(&self, hit: &Hit, below: f32, above: f32) -> Option<Vec3> {
        self.steps.borrow_mut().push(Step::OnMesh(*hit, [below, above]));
        self.on_mesh
    }

    fn has_room(&self, hit: &Hit, radius: f32) -> bool {
        self.steps.borrow_mut().push(Step::HasRoom(*hit, radius));
        self.has_room
    }

    fn room_near(&self, hit: &Hit, radius: f32, farthest: f32) -> Option<Vec3> {
        self.steps.borrow_mut().push(Step::RoomNear(*hit, [radius, farthest]));
        self.room_near
    }

    fn mark(&mut self, hit: &Hit) -> Option<ReferenceKey> {
        self.steps.borrow_mut().push(Step::Mark(*hit));
        self.has_mark.then(|| actor(3).into())
    }

    fn refuse(&mut self) {
        self.steps.borrow_mut().push(Step::Refuse);
    }
}

/// What the game calls on the way to a place.
mod land {
    use super::*;

    thread_local! {
        pub static LAND: RefCell<Land> = RefCell::default();
        pub static SIGHT: Cell<Sight> = Cell::default();
        pub static RADIUS: Cell<f32> = const { Cell::new(0.0) };
    }

    fn read(place: *const Vec3) -> Vec3 {
        // SAFETY: the game passes three numbers.
        unsafe { place.read_unaligned() }
    }

    fn with<R>(answer: impl FnOnce(&Land) -> R) -> R {
        LAND.with_borrow(answer)
    }

    /// A place and the thing there, as the game's cell of that place has the number of the thing.
    fn hit(place: *const Vec3, cell: usize) -> Hit {
        let thing = (cell != 0).then(|| actor(get::<usize>(cell, 8)).into());
        Hit { place: read(place), thing }
    }

    pub extern "win64" fn forget(handle: *mut u32) {
        write(handle, 0);
    }

    pub extern "win64" fn is_first_person(_: usize, view: u32) -> bool {
        assert_eq!(view, 0);
        SIGHT.get().lens.is_some()
    }

    pub extern "win64" fn lens(_: usize, place: *mut Vec3) {
        write(place, SIGHT.get().lens.unwrap_or_default());
    }

    pub extern "win64" fn eyes(_: usize, place: *mut Vec3) {
        write(place, SIGHT.get().eyes);
    }

    pub extern "win64" fn shoulder(_: usize, place: *mut Vec3) {
        write(place, SIGHT.get().shoulder.unwrap_or_default());
    }

    pub extern "win64" fn filter(_: usize, place: *mut u32) -> *mut u32 {
        write(place, 0x7_0000)
    }

    pub extern "win64" fn line(pick: usize, filter: u32, from: *const Vec3, direction: *const Vec3, length: f32) {
        assert_eq!(filter, 0x7_0029);
        write((pick + 0xc0) as *mut usize, 0);
        with(|land| land.steps.borrow_mut().push(Step::Ray(read(from), read(direction), length)));
    }

    /// Gives back what it met, where the game has its own units.
    pub extern "win64" fn pick(_: usize, pick: usize) -> usize {
        let Some(hit) = with(|land| land.hit) else { return 0 };
        write((pick + 0x60) as *mut Vec3, hit.place);
        1
    }

    pub extern "win64" fn thing_there() -> usize {
        with(|land| land.hit.and_then(|hit| hit.thing)).map_or(0, |thing| MADE.get()[index(thing)])
    }

    pub extern "win64" fn no_world() -> usize {
        0
    }

    pub extern "win64" fn is_inside() -> bool {
        true
    }

    thread_local! {
        static CELL: Cell<usize> = const { Cell::new(0) };
    }

    pub extern "win64" fn cell(_: usize, cell: usize, _: usize) -> bool {
        CELL.set(cell);
        true
    }

    pub extern "win64" fn on_mesh(
        _: usize,
        _: usize,
        place: *const Vec3,
        heights: *const [f32; 4],
        found: *mut Vec3,
    ) -> bool {
        // SAFETY: the game passes its filter, which begins with its functions.
        let [_, _, below, above] = unsafe { heights.read_unaligned() };
        let hit = hit(place, CELL.get());
        with(|land| {
            land.steps.borrow_mut().push(Step::OnMesh(hit, [below, above]));
            if let Some(place) = land.on_mesh {
                write(found, place);
            }
            land.on_mesh.is_some()
        })
    }

    pub extern "win64" fn radius() -> f32 {
        RADIUS.get()
    }

    /// A location of the game is made of its place, and here the cell after it.
    pub extern "win64" fn location(_: usize, location: usize, place: *const Vec3, cell: usize) -> usize {
        write(location as *mut Vec3, read(place));
        write((location + 0x10) as *mut usize, cell);
        location
    }

    pub extern "win64" fn copy_location(to: usize, from: usize) -> usize {
        write(to as *mut [usize; 3], get(from, 0));
        to
    }

    pub extern "win64" fn has_room(_: usize, location: usize, radius: f32) -> bool {
        let hit = hit(location as *const Vec3, get(location, 0x10));
        with(|land| {
            land.steps.borrow_mut().push(Step::HasRoom(hit, radius));
            land.has_room
        })
    }

    pub extern "win64" fn request(request: usize) -> usize {
        // Nothing else belongs to it.
        write((request + 0x140) as *mut usize, 0);
        request
    }

    pub extern "win64" fn room_near(_: usize, request: *const usize, found: *mut Vec3) -> bool {
        // SAFETY: the game passes a pointer to its request.
        let request = unsafe { *request };
        let start = request + 0x10;
        let hit = hit(start as *const Vec3, get(start, 0x10));
        assert_eq!(get::<Vec3>(request, 0x148), hit.place);
        assert_eq!(get::<f32>(request, 0x178), 0.01);
        with(|land| {
            land.steps.borrow_mut().push(Step::RoomNear(hit, [get(request, 0xc0), get(request, 0x17c)]));
            if let Some(place) = land.room_near {
                write(found, place);
            }
            land.room_near.is_some()
        })
    }

    pub extern "win64" fn mark(_: usize, place: *mut u32, data: usize) -> *mut u32 {
        let hit = hit((data + 8) as *const Vec3, get(data, 0x28));
        with(|land| {
            land.steps.borrow_mut().push(Step::Mark(hit));
            write(place, if land.has_mark { 3 } else { 0 })
        })
    }

    pub extern "win64" fn refuse(_: usize, _: usize, group: u32, line: u32) {
        assert_eq!((group, line), (4, 0x14));
        with(|land| land.steps.borrow_mut().push(Step::Refuse));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn companions_are_sent_to_the_same_places() {
    use land::*;

    /// How many units the game has for a unit of physics.
    const SCALE: usize = 0x1_4379_5a40;
    const CAMERA: usize = 0x1_458c_eb28;

    let replaced: [(usize, *const c_void); 27] = [
        (0x1_405f_3550, forget as *const c_void),
        (0x1_4002_3740, calls::resolve as *const c_void),
        (0x1_40d8_9690, calls::handle_of as *const c_void),
        (0x1_4124_e7f0, is_first_person as *const c_void),
        (0x1_4124_9d70, lens as *const c_void),
        (0x1_4124_9f70, eyes as *const c_void),
        (0x1_4124_a6b0, shoulder as *const c_void),
        (0x1_40d9_61b0, filter as *const c_void),
        (0x1_4042_6080, line as *const c_void),
        (0x1_403b_4aa0, pick as *const c_void),
        (0x1_4040_8580, thing_there as *const c_void),
        (0x1_4040_f290, no_world as *const c_void),
        (0x1_4040_f230, is_inside as *const c_void),
        (0x1_4076_c130, cell as *const c_void),
        (0x1_4076_8b50, on_mesh as *const c_void),
        (0x1_40d8_64d0, radius as *const c_void),
        (0x1_4076_8860, location as *const c_void),
        (0x1_40d7_1b70, nothing as *const c_void),
        (0x1_4249_1100, has_room as *const c_void),
        (0x1_4078_e5e0, request as *const c_void),
        (0x1_4248_91f0, copy_location as *const c_void),
        (0x1_4076_8f60, room_near as *const c_void),
        (0x1_4248_91c0, nothing as *const c_void),
        (0x1_4077_b5a0, nothing as *const c_void),
        (0x1_4006_b2a0, calls::values as *const c_void),
        (0x1_4011_40b0, mark as *const c_void),
        (0x1_40e3_a4d0, refuse as *const c_void),
    ];
    let mut game = game();
    with_replaced(&mut game, &replaced, |game| {
        let mut made = make_objects(game);
        for index in 0..OBJECTS {
            // The ground is in the cell that the player is in, which has no number here.
            let cell = Box::leak(Memory::new());
            cell.set(8, index);
            made.objects[index].set(0xb8, if index == 0 { 0 } else { cell.address() });
        }
        let mut world = Memory::new();
        let mut lens = Memory::new();
        let mut camera = Memory::new();
        let mut view = Memory::new();
        world.set(0x140, lens.address());
        // SAFETY: places in the game's data, and the signature of this function.
        let find: extern "win64" fn(usize, *mut u32) -> *mut u32 = unsafe {
            *game.global::<f32>(SCALE) = 1.0;
            *game.global::<usize>(CAMERA) = camera.address();
            *game.global::<usize>(0x1_45aa_4358) = world.address();
            game.function(0x1_40eb_6810)
        };
        let mut random = Random::new(33);
        let mut marked = 0;
        for case in 0..40_000 {
            let settings: SendSettings = game.settings(case);
            let sight = Sight {
                lens: chance(&mut random, 0.4).then(|| some_place(&mut random)),
                position: some_place(&mut random),
                eyes: some_place(&mut random),
                shoulder: chance(&mut random, 0.5).then(|| some_place(&mut random)),
                direction: some_place(&mut random),
            };
            let mut land = || Land {
                hit: chance(&mut random, 0.9).then(|| Hit {
                    place: some_place(&mut random),
                    thing: chance(&mut random, 0.5).then(|| actor(4).into()),
                }),
                on_mesh: chance(&mut random, 0.7).then(|| some_place(&mut random)),
                has_room: chance(&mut random, 0.5),
                room_near: chance(&mut random, 0.6).then(|| some_place(&mut random)),
                has_mark: chance(&mut random, 0.9),
                steps: RefCell::default(),
            };
            let mut ours = land();
            LAND.set(copy(&ours));
            SIGHT.set(sight);
            RADIUS.set(random.between(5.0, 200.0));
            made.objects[0].set(0xd0, sight.position);
            made.objects[0].set(0xb1c, 1u32);
            made.objects[0].set(0x7e8, if case % 2 == 0 { 0usize } else { 1 });
            lens.set(0x70, sight.direction);
            // Whose eyes the camera looks through, and how.
            camera.set(0x64, 0u32);
            view.set(0x20, if sight.shoulder.is_some() { 8u32 + case as u32 % 3 } else { case as u32 % 8 });
            camera.set(0x28, if sight.shoulder.is_none() && case % 3 == 0 { 0 } else { view.address() });

            let mut handle = 9;
            find(made.objects[0].address(), &mut handle);
            let mark = sight.send(RADIUS.get(), &mut ours, &settings);
            let original = LAND.with_borrow(|land| land.steps.take());
            assert_eq!(ours.steps.take(), original, "case {case}: {sight:?}, {ours:?}");
            assert_eq!(mark.map_or(0, index) as u32, handle, "case {case}");
            marked += handle;
        }
        assert!(marked > 10_000);
    });
}

fn some_place(random: &mut Random) -> Vec3 {
    Vec3::from_array([0; 3].map(|_| random.between(-4000.0, 4000.0)))
}

/// The same answers, before anything was asked.
fn copy(land: &Land) -> Land {
    Land { steps: RefCell::default(), ..*land }
}

thread_local! {
    static SNEAKS: RefCell<Vec<SneakDeed>> = const { RefCell::new(Vec::new()) };
    static POSTURE: Cell<Posture> = Cell::default();
    /// The list of followers, as the game has it: two numbers for each, and the length of the list.
    static FOLLOWERS: Cell<[usize; 6]> = const { Cell::new([0; 6]) };
}

/// What the game calls when the player sneaks.
mod sneaks {
    use super::*;

    fn note(deed: SneakDeed) {
        SNEAKS.with_borrow_mut(|deeds| deeds.push(deed));
    }

    pub extern "win64" fn has_power_armor() -> bool {
        POSTURE.get().has_power_armor
    }

    pub extern "win64" fn swims() -> bool {
        POSTURE.get().swims
    }

    pub extern "win64" fn rides() -> bool {
        POSTURE.get().rides
    }

    pub extern "win64" fn sneak(_: usize, sneaks: bool) -> bool {
        note(SneakDeed::Sneak(sneaks));
        true
    }

    pub extern "win64" fn followers() -> usize {
        FOLLOWERS.with(|list| list.as_ptr().addr())
    }

    /// Makes room for one more in the list on the stack, which here is a place of ours.
    pub extern "win64" fn make_room(length: *mut u32) -> u32 {
        // SAFETY: the length of the game's list.
        let index = unsafe { *length };
        write(length, index + 1);
        index
    }

    thread_local! {
        static ROOM: Cell<[u32; 8]> = const { Cell::new([0; 8]) };
    }

    /// The list begins with its memory, which follows at 8.
    pub extern "win64" fn begin_list(_: usize, memory: *const usize) {
        // SAFETY: the game passes its functions and then where the memory is noted.
        let list = unsafe { *memory.add(1) };
        write((list + 8) as *mut usize, ROOM.with(|room| room.as_ptr().addr()));
    }

    pub extern "win64" fn no_list(length: *mut u32) {
        write(length, 0);
    }

    pub extern "win64" fn choose_package(object: usize, is_now: bool, resets: bool) {
        assert!(!is_now && !resets);
        note(SneakDeed::ChoosePackage(actor(index_of(object))));
    }

    pub extern "win64" fn picked_changed() {
        note(SneakDeed::TellPickedChanged);
    }

    pub extern "win64" fn meter(_: usize, seconds: f32) {
        assert_eq!(seconds, 0.0);
        note(SneakDeed::ShowMeter);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn followers_hear_of_sneaking_alike() {
    use sneaks::*;

    let replaced: [(usize, *const c_void); 16] = [
        (0x1_40e2_3070, swims as *const c_void),
        (0x1_409c_c980, has_power_armor as *const c_void),
        (0x1_4002_4370, rides as *const c_void),
        (0x1_40db_85b0, sneak as *const c_void),
        (0x1_41b1_0d00, no_list as *const c_void),
        (0x1_41b1_0d50, begin_list as *const c_void),
        (0x1_41b1_0d80, make_room as *const c_void),
        (0x1_41b1_14b0, nothing as *const c_void),
        (0x1_41b1_0fc0, nothing as *const c_void),
        (0x1_41b1_0930, nothing as *const c_void),
        (0x1_41b1_0bf0, nothing as *const c_void),
        (0x1_4008_91b0, followers as *const c_void),
        (0x1_4002_3740, calls::resolve as *const c_void),
        (0x1_40d7_f980, choose_package as *const c_void),
        (0x1_4016_4320, picked_changed as *const c_void),
        (0x1_40eb_2ea0, meter as *const c_void),
    ];
    let mut game = game();
    with_replaced(&mut game, &replaced, |game| {
        // SAFETY: the signature of this function.
        let set: extern "win64" fn(usize, bool) -> bool = unsafe { game.function(0x1_40eb_f4a0) };
        let mut made = make_objects(game);
        for case in 0..128u32 {
            let bit = |index: u32| case >> index & 1 == 1;
            let posture = Posture { sneaks: bit(0), swims: bit(1), has_power_armor: bit(2), rides: bit(3) };
            let count = case as usize >> 5;
            POSTURE.set(posture);
            let handles = [2u64, 1, 3];
            let list = Box::leak(Box::new(handles));
            FOLLOWERS.set([0, 0, 0, list.as_ptr().addr(), 0, count]);
            made.objects[0].set(0x134, u32::from(posture.sneaks) << 11);
            set(made.objects[0].address(), bit(4));
            let followers: Vec<_> = handles[..count].iter().map(|&handle| actor(handle as usize)).collect();
            let ours: Vec<_> = posture.sneak(bit(4), &followers).collect();
            assert_eq!(ours, SNEAKS.take(), "{posture:?}");
        }
    });
}
