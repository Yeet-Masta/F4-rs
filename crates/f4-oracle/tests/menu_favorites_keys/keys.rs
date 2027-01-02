//! Keys of things, and using what has one.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::random::Random;
use f4_forms::{FormId, Forms, equipment::WeaponKind};
use f4_oracle::game::Game;
use f4_ui::{
    favorites::{self, Bag, Favorites, Hindrances, Host, PLACES, Place},
    pipboy::{
        data::Tree,
        items::{page::Stack, source::Items},
    },
};
use f4_world::Message;

use super::{
    Address, call,
    loaded::Loaded,
    locked,
    player::Both,
    read,
    stage::{Belongings, PLAYER, Shelf, Theirs, default_object, rules, some_object, with_stage},
    write, zeros,
};

/// What one side wanted of the rest of the game.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The `FavoritesManager`.
static MANAGER: AtomicUsize = AtomicUsize::new(0);
/// The form of the weapon in the player's hands, its stack, and the shots in it.
static WEAPON: AtomicUsize = AtomicUsize::new(0);
static WEAPON_STACK: AtomicU32 = AtomicU32::new(0);
static SHOTS: AtomicU32 = AtomicU32::new(0);

/// Fields of the `FavoritesManager`.
mod field {
    /// The parts that hear of changes in an inventory, and of keys.
    pub const HEARS_THINGS: usize = 0x20;
    pub const HEARS_KEYS: usize = 0x28;
    pub const LAST: usize = 0x90;
    pub const SHOTS: usize = 0x1b8;
    pub const ALLOWS_STIMPAKS: usize = 0x2c8;
}
/// Where the player has how many shots are in the next weapon.
const NEXT_SHOTS: usize = 0xd88;

fn say(what: String) {
    locked(&LOG).push(what);
}

fn heard() -> Vec<String> {
    std::mem::take(&mut locked(&LOG))
}

fn original<R>(address: usize, arguments: [Address; 2]) -> R {
    // SAFETY: only for functions of the game with two arguments of this size, which the callers look up.
    unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(Address, Address) -> R>(address)(
            arguments[0],
            arguments[1],
        )
    }
}

/// The form of an `InventoryInterface::Handle`.
fn object_of(handle: Address) -> u32 {
    /// `BGSInventoryInterface::GetObjectA`
    const OBJECT: usize = 0x1_401a_3740;
    let interface = read(super::stage::INTERFACE, 0);
    read(original::<Address>(OBJECT, [interface, handle]), 0x14)
}

mod instead {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }
    /// `BSTEventSource<InventoryInterface::FavoriteChangedEvent>::Notify`, which only tells the manager here.
    pub extern "win64" fn tell_key(_: Address, event: Address) {
        const HEAR: usize = 0x1_4126_fb70;
        original::<u32>(HEAR, [MANAGER.load(Relaxed) + field::HEARS_KEYS, event]);
    }
    /// `Actor::GetCurrentWeapon`: the form, and nothing about its parts.
    pub extern "win64" fn weapon(_: Address, weapon: *mut [Address; 2]) -> *mut [Address; 2] {
        // SAFETY: the game gives a place for both.
        unsafe { weapon.write([WEAPON.load(Relaxed), 0]) };
        weapon
    }
    /// `TESObjectREFR::GetInventoryItemStack`
    pub extern "win64" fn weapon_stack() -> u32 {
        WEAPON_STACK.load(Relaxed)
    }
    /// `Actor::GetCurrentAmmoCount`
    pub extern "win64" fn shots() -> u32 {
        SHOTS.load(Relaxed)
    }
    /// `PlayerCharacter::SetStimpakTarget`
    pub extern "win64" fn heal(_: Address, whom: Address) {
        assert_eq!(whom, 0, "nobody else");
        say("heals".into());
    }
    /// `ActorEquipManager::ToggleEquipItem`
    pub extern "win64" fn toggle(_: Address, player: Address, handle: Address, stack: u32) -> bool {
        let object = object_of(handle);
        let shots: i32 = read(player, NEXT_SHOTS);
        say(format!("uses {object:x} {stack} with {shots}"));
        object.is_multiple_of(2)
    }
    /// `AIProcess::Update3dModel`
    pub extern "win64" fn refresh() {
        say("draws the player".into());
    }
    /// `TESObjectREFR::GetInventoryItemInstanceData`
    pub extern "win64" fn parts(_: Address, object: Address, stack: u32) -> Address {
        say(format!("model {:x} {stack}", read::<u32>(object, 0x14)));
        0
    }
}

/// The functions that are replaced for the keys.
pub fn replacements() -> Vec<(usize, *const c_void)> {
    let nothing = instead::nothing as *const c_void;
    vec![
        (0x1_401a_4fd0, instead::tell_key as *const c_void),
        (0x1_40df_fd00, instead::weapon as *const c_void),
        (0x1_403f_dfc0, instead::weapon_stack as *const c_void),
        (0x1_40d8_ea40, instead::shots as *const c_void),
        (0x1_40eb_9fc0, instead::heal as *const c_void),
        (0x1_40e1_c750, instead::toggle as *const c_void),
        (0x1_40e3_c9c0, instead::refresh as *const c_void),
        (0x1_403f_e0e0, instead::parts as *const c_void),
        // What keeps the HUD quiet, and the files that are read early, with `TESObjectWEAP::QueueModelsImpl`.
        (0x1_40ec_2130, nothing),
        (0x1_40ec_2180, nothing),
        (0x1_40d2_43d0, nothing),
        (0x1_41ca_7bd0, nothing),
        (0x1_41ca_7d50, nothing),
        (0x1_4034_de90, nothing),
        (0x1_400d_4500, nothing),
        // `BSTValueEventSink<QuickContainerStateEvent>`, which hears of the HUD.
        (0x1_40a8_c1c0, nothing),
    ]
}

/// The player's things in the port, as [`Favorites`] gets to them.
struct Own<'a> {
    forms: &'a Forms,
    both: &'a mut Both,
    tree: &'a Tree,
    stimpaks: [Option<FormId>; 2],
    next_shots: i32,
}

impl Bag for Own<'_> {
    fn tree(&self) -> &Tree {
        self.tree
    }
    fn keys(&self, object: FormId) -> Vec<Option<i8>> {
        let held = self.both.ours.get(object).map_or(&[][..], |held| held.stacks());
        held.iter().map(|stack| stack.particulars.item.favorite_key).collect()
    }
    fn set_key(&mut self, stack: Stack, key: Option<i8>) {
        self.both.ours.set_favorite(stack.object, Some(stack.place.into()), key, self.forms);
    }
}

impl Host for Own<'_> {
    fn forms(&self) -> &Forms {
        self.forms
    }
    fn hindrances(&self) -> Hindrances {
        Hindrances::empty()
    }
    fn weapon(&self) -> Option<Stack> {
        let weapon = WEAPON.load(Relaxed);
        let place = WEAPON_STACK.load(Relaxed) as u16;
        (weapon != 0).then(|| Stack { object: FormId(read(weapon, 0x14)), place })
    }
    fn shots(&self) -> u32 {
        SHOTS.load(Relaxed)
    }
    fn is_stimpak(&self, object: FormId) -> bool {
        self.stimpaks.contains(&Some(object))
    }
    fn heal_player(&mut self) {
        say("heals".into());
    }
    fn load_next_weapon(&mut self, shots: u32) {
        self.next_shots = shots.cast_signed();
    }
    fn toggle(&mut self, Stack { object, place }: Stack) -> bool {
        say(format!("uses {:x} {place} with {}", object.0, self.next_shots));
        object.0.is_multiple_of(2)
    }
    fn refresh_player(&mut self) {
        say("draws the player".into());
    }
    fn keep_model(&mut self, _: Place, weapon: Option<Stack>) {
        if let Some(Stack { object, place }) = weapon {
            say(format!("model {:x} {place}", object.0));
        }
    }
    fn play(&mut self, _: &str) {
        unreachable!("only for a key");
    }
    fn send(&mut self, _: Message) {
        unreachable!("only for a key");
    }
}

/// What happens to the player's favorites.
#[derive(Clone, Copy, Debug)]
enum Step {
    Assign,
    Lose,
    GetNew,
    Use,
    Load,
    Reload,
    KeepModels,
    Stimpaks,
    TakeWeapon,
}

const STEPS: [Step; 14] = [
    Step::Assign,
    Step::Assign,
    Step::Assign,
    Step::Assign,
    Step::Assign,
    Step::Lose,
    Step::GetNew,
    Step::GetNew,
    Step::Use,
    Step::Use,
    Step::Use,
    Step::KeepModels,
    Step::TakeWeapon,
    Step::Reload,
];

/// A handle for a thing of the player.
fn handle_of(object: FormId, loaded: &Loaded, game: &Game) -> Address {
    const MAKE: usize = 0x1_401a_33e0;
    let (handle, owner) = (zeros(0x10), zeros(0x10));
    write(owner, 0, PLAYER);
    call!(game, MAKE, fn(Address, Address, Address) -> Address, handle, owner, loaded.address(object));
    handle
}

/// The player with what they have, and both lists of the Pip-Boy.
struct Test<'a> {
    loaded: &'static Loaded,
    game: &'a Game,
    player: Address,
    manager: Address,
    belongings: Belongings,
    tree: Tree,
    ours: Favorites,
    /// What the player had before, so that they can get it again.
    lost: Vec<FormId>,
}

impl<'a> Test<'a> {
    fn new(loaded: &'static Loaded, game: &'a Game, player: Address, random: &mut Random) -> Self {
        /// `FavoritesManager::FavoritesManager`
        const MAKE: usize = 0x1_4126_f2c0;
        let manager = zeros(0x400);
        call!(game, MAKE, fn(Address) -> Address, manager);
        MANAGER.store(manager, Relaxed);
        WEAPON.store(0, Relaxed);
        write(player, NEXT_SHOTS, 0);
        // Somebody who is in the world.
        write(player, 0x300, zeros(0x10));
        let mut belongings = Belongings::new(game);
        for _ in 0..1 + random.below(14) {
            let object = some_object(random, loaded, &belongings);
            if !belongings.stacks.iter().any(|(other, _)| *other == object) {
                belongings.add(object, random, &loaded.forms);
            }
        }
        let stimpak = default_object("StimpackObject_DO", &loaded.forms).unwrap();
        belongings.add(stimpak, random, &loaded.forms);
        // A weapon that is loaded, and one that is not.
        for kind in [WeaponKind::Gun, WeaponKind::Grenade] {
            let all: Vec<_> = loaded.forms.weapons.iter().filter(|form| form.data.stats.kind == Some(kind)).collect();
            let object = all[random.below(all.len() as u32) as usize].id;
            if !belongings.stacks.iter().any(|(other, _)| *other == object) {
                belongings.add(object, random, &loaded.forms);
            }
        }
        // Keys without a place are a case of their own.
        for (_, stack) in &mut belongings.stacks {
            stack.particulars.item.favorite_key = None;
        }
        let ours = Favorites::default();
        let mut test =
            Self { loaded, game, player, manager, belongings, tree: Tree::default(), ours, lost: Vec::new() };
        test.refill();
        test
    }

    /// Gives both sides the things anew, and fills both lists.
    fn refill(&mut self) {
        let Self { loaded, game, player, belongings, tree, .. } = self;
        belongings.hand_over(*player, loaded, game);
        *tree = Tree::default();
        let shelf = Shelf::new(&loaded.forms, &belongings.both, vec![]);
        use f4_ui::pipboy::data::Source;
        Items::new(rules(game, 0), &loaded.forms).fill(tree, &shelf, true);
        Theirs::new(game).fill();
    }

    /// Lets our favorites work.
    fn with_ours<R>(&mut self, work: impl FnOnce(&mut Favorites, &mut Own<'_>) -> R) -> R {
        let Self { loaded, player, belongings, tree, ours, .. } = self;
        let forms = &loaded.forms;
        let stimpaks = ["StimpackObject_DO", "SuperStimpackObject_DO"].map(|name| default_object(name, forms));
        let next_shots = read(*player, NEXT_SHOTS);
        work(ours, &mut Own { forms, both: &mut belongings.both, tree, stimpaks, next_shots })
    }

    /// Compares what both remember and the keys of all stacks, and takes the keys over for the next step.
    fn check(&mut self, about: &str) {
        /// `BGSInventoryItem::GetQuickkeyIndex`
        const KEY: usize = 0x1_401a_7190;
        const NO_KEY: i8 = -2;

        for place in Place::all() {
            let last = self.ours.last(place).map_or(0, |last| self.loaded.address(last));
            let theirs: Address = read(self.manager, field::LAST + place.number() * 8);
            assert_eq!(last, theirs, "{about}: last at {place:?}");
        }
        let shots: [i32; PLACES] = read(self.manager, field::SHOTS);
        assert_eq!(self.ours.saved_shots(), shots, "{about}");

        let both = &self.belongings.both;
        for (index, held) in both.ours.held().iter().enumerate() {
            for (stack, ours) in held.stacks().iter().enumerate() {
                let ours = ours.particulars.item.favorite_key;
                let theirs = call!(self.game, KEY, fn(Address, u32) -> i8, both.item(index), stack as u32);
                assert_eq!(ours.unwrap_or(NO_KEY), theirs, "{about}: {} {stack}", held.object());
            }
        }
        let stacks = both.ours.held().iter().flat_map(|held| held.stacks().iter().map(|s| (held.object(), s.clone())));
        self.belongings.stacks = stacks.collect();
    }

    /// Something that the player has: often what they hold, or another weapon.
    fn some_kind(&self, kinds: &[FormId], random: &mut Random) -> FormId {
        let held = kinds.iter().copied().find(|kind| self.loaded.address(*kind) == WEAPON.load(Relaxed));
        let weapons: Vec<_> =
            kinds.iter().copied().filter(|kind| self.loaded.forms.weapons.get(*kind).is_some()).collect();
        match (random.below(3), held) {
            (0, Some(held)) => held,
            (1, _) if !weapons.is_empty() => weapons[random.below(weapons.len() as u32) as usize],
            _ => kinds[random.below(kinds.len() as u32) as usize],
        }
    }

    /// Gives some stacks of a thing a key, or takes it away.
    fn assign(&mut self, random: &mut Random) {
        let (game, manager) = (self.game, self.manager);
        let kinds = self.belongings.kinds();
        const ASSIGN: usize = 0x1_4127_0000;
        let object = self.some_kind(&kinds, random);
        let number = self.belongings.both.ours.get(object).unwrap().stacks().len() as u32;
        let stacks: Vec<_> = (0..number).filter(|_| random.below(3) != 0).collect();
        // When the game takes a key away, it also looks anew at the keys of the first thing that has none. This is an
        // oversight that only shows for something of which one stack has a key and another has none.
        let has_both = |object: FormId| {
            let keys = self.belongings.stacks.iter().filter(|(other, _)| *other == object);
            let (with, without): (Vec<_>, Vec<_>) =
                keys.partition(|(_, stack)| stack.particulars.item.favorite_key.is_some());
            !with.is_empty() && !without.is_empty()
        };
        let is_harmless = !kinds.iter().copied().any(has_both);
        let key = (!is_harmless || random.below(8) != 0).then(|| random.below(PLACES as u32) as i8);
        let list = zeros(0x20);
        write(list, 0, stacks.as_ptr());
        write(list, 0x10, number.min(stacks.len() as u32));
        let handle = handle_of(object, self.loaded, game);
        // The number that the game has for no key.
        const NO_KEY: i32 = -2;
        let number = key.map_or(NO_KEY, i32::from);
        call!(game, ASSIGN, fn(Address, Address, Address, i32), manager, handle, list, number);
        let stacks: Vec<_> = stacks.iter().map(|stack| *stack as u16).collect();
        self.with_ours(|ours, bag| ours.assign(object, &stacks, key, bag));
    }

    /// Gives the player something again that they had before.
    fn get_new(&mut self, random: &mut Random) {
        let (game, manager) = (self.game, self.manager);
        let Some(object) = self.lost.pop() else { return };
        self.belongings.add(object, random, &self.loaded.forms);
        for (_, stack) in self.belongings.stacks.iter_mut().filter(|(other, _)| *other == object) {
            stack.particulars.item.favorite_key = None;
        }
        self.refill();
        /// The number for things that are new.
        const NEW: u16 = 2;
        const HEAR: usize = 0x1_4126_fa80;
        let event = zeros(0x20);
        write(event, 0, NEW);
        write(event, 4, PLAYER);
        write(event, 8, self.loaded.address(object));
        write(event, 0x10, [1_u32, 0]);
        let listener = manager + field::HEARS_THINGS;
        call!(game, HEAR, fn(Address, Address, Address) -> u32, listener, event, 0);
        self.with_ours(|ours, bag| ours.hear_new(object, 0, bag));
    }

    /// Loads the save of somebody who has one key twice.
    fn load(&mut self, random: &mut Random) {
        let (game, manager) = (self.game, self.manager);
        const FINISH: usize = 0x1_4127_10d0;
        for (_, stack) in &mut self.belongings.stacks {
            let key = (random.below(3) != 0).then(|| random.below(14) as i8 - 1);
            stack.particulars.item.favorite_key = key;
        }
        self.refill();
        call!(game, FINISH, fn(Address, Address), manager, 0);
        let objects: Vec<_> = self.belongings.both.ours.held().iter().map(|held| held.object()).collect();
        self.with_ours(|ours, bag| ours.finish_load(&objects, bag));
    }

    /// Loads the models of one place or of all.
    fn keep_models(&mut self, random: &mut Random) {
        let (game, manager) = (self.game, self.manager);
        const ONE: usize = 0x1_4127_0140;
        if random.below(2) == 0 {
            let place = Place::new(random.below(PLACES as u32)).unwrap();
            call!(game, ONE, fn(Address, i32), manager, place.number() as i32);
            let theirs = heard();
            self.with_ours(|_, host| favorites::keep_model(place, host));
            assert_eq!(heard(), theirs);
        } else {
            // The tests for the Pip-Boy replace this one. It does the same for each place.
            for place in Place::all() {
                call!(game, ONE, fn(Address, i32), manager, place.number() as i32);
            }
            let theirs = heard();
            self.with_ours(|_, host| favorites::keep_models(host));
            assert_eq!(heard(), theirs);
        }
    }

    fn step(&mut self, step: Step, random: &mut Random) {
        let (game, manager) = (self.game, self.manager);
        let kinds = self.belongings.kinds();
        let any = |random: &mut Random| kinds[random.below(kinds.len() as u32) as usize];
        match step {
            Step::Assign => self.assign(random),
            Step::Lose => {
                let object = any(random);
                if kinds.len() > 1 {
                    self.belongings.stacks.retain(|(other, _)| *other != object);
                    self.lost.push(object);
                }
            }
            Step::GetNew => self.get_new(random),
            Step::Use => {
                const USE: usize = 0x1_4126_fcb0;
                SHOTS.store(random.below(50), Relaxed);
                // Mostly one that has something.
                let keys = self.belongings.stacks.iter().filter_map(|(_, stack)| stack.particulars.item.favorite_key);
                let taken: Vec<_> = keys.filter_map(Place::new).collect();
                let place = if taken.is_empty() || random.below(4) == 0 {
                    Place::new(random.below(PLACES as u32)).unwrap()
                } else {
                    taken[random.below(taken.len() as u32) as usize]
                };
                write(self.player, NEXT_SHOTS, -7);
                let theirs = call!(game, USE, fn(Address, i32) -> bool, manager, place.number() as i32);
                let their_log = heard();
                write(self.player, NEXT_SHOTS, -7);
                let ours = self.with_ours(|ours, host| ours.use_at(place, host));
                assert_eq!((ours, heard()), (theirs, their_log), "{place:?}");
            }
            Step::Load => self.load(random),
            Step::Reload => {
                const FORGET: usize = 0x1_4126_fec0;
                call!(game, FORGET, fn(Address), manager);
                self.with_ours(|ours, host| ours.forget_shots(host));
            }
            Step::KeepModels => self.keep_models(random),
            Step::Stimpaks => {
                self.ours.allows_stimpaks = !self.ours.allows_stimpaks;
                write(manager, field::ALLOWS_STIMPAKS, self.ours.allows_stimpaks);
            }
            Step::TakeWeapon => {
                let object = self.some_kind(&kinds, random);
                let number = self.belongings.both.ours.get(object).unwrap().stacks().len() as u32;
                let has_one = random.below(5) != 0;
                WEAPON.store(if has_one { self.loaded.address(object) } else { 0 }, Relaxed);
                WEAPON_STACK.store(random.below(number), Relaxed);
            }
        }
    }
}

/// How many players a test makes up: these, or twenty times as many if `F4_ALL_MENUS` is set.
fn rounds(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_MENUS").is_some() { usual * 20 } else { usual }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn favorites_are_kept_and_used_the_same() {
    with_stage(|loaded, game, player| {
        // `InitSDM` of the one that has all sources of events.
        call!(game, 0x1_41b1_b4f0, fn());
        for seed in 0..rounds(60) {
            let random = &mut Random::new(seed + 1);
            let mut test = Test::new(loaded, game, player, random);
            if seed % 3 == 0 {
                test.step(Step::Load, random);
                test.check(&format!("player {seed} at first"));
                test.refill();
            }
            for number in 0..30 {
                let step = if random.below(12) == 0 { Step::Stimpaks } else { STEPS[random.below(14) as usize] };
                test.step(step, random);
                test.check(&format!("player {seed}, step {number}, {step:?}"));
                // Whoever holds a thing that is gone has nothing in their hands.
                let weapon = WEAPON.load(Relaxed);
                let is_there =
                    weapon != 0 && test.belongings.stacks.iter().any(|(object, _)| loaded.address(*object) == weapon);
                if !is_there {
                    WEAPON.store(0, Relaxed);
                }
                test.refill();
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn another_game_forgets_the_same() {
    with_stage(|loaded, game, player| {
        call!(game, 0x1_41b1_b4f0, fn());
        let random = &mut Random::new(5);
        let mut test = Test::new(loaded, game, player, random);
        for step in [Step::Load, Step::Stimpaks, Step::TakeWeapon, Step::Use, Step::Use] {
            test.step(step, random);
        }
        test.ours.load_shots(&[7, -1, 30]);
        write(test.manager, field::SHOTS, [7_i32, -1, 30, -1, -1, -1, -1, -1, -1, -1, -1, -1]);
        test.check("with something to forget");
        assert!(Place::all().any(|place| test.ours.last(place).is_some()));
        // `FavoritesManager::Revert`
        call!(game, 0x1_4127_0f30, fn(Address, Address), test.manager, 0);
        test.ours.begin_game();
        assert_eq!(read::<bool>(test.manager, field::ALLOWS_STIMPAKS), test.ours.allows_stimpaks);
        test.check("after that");
    });
}
