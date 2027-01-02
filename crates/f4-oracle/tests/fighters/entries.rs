//! How people begin to fight, and how they stop.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::{
    combat::{
        actor::{
            attacked::{Assault, AssaultSettings, Means, Victim, be_attacked},
            enmity::{Person, Society},
            entry::{Arena, Deed, EntrySettings, Leaver, Newcomer, Opponent, RunOnce, Side, end, enter},
        },
        controller::GroupId,
    },
    detection::FightReaction,
    life::LifeState,
};
use f4_core::random::Random;
use f4_forms::{FormId, Link, package::Package};
use f4_oracle::game::Game;
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::{
    crowd::{Crowd, place, process},
    enmity::cases,
    town::{Object, call, read, write, zeroed},
};

/// One thing that happened, in either. People are numbered by their places in the crowd.
#[derive(Clone, Debug, PartialEq)]
enum Note {
    Did(usize, Deed),
    Joined(usize, SideOf),
    Showed(usize, String),
}

/// A side, with the number of a target or of somebody in a group.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SideOf {
    With(usize),
    Against(usize),
}

/// What is known of somebody beyond what the [`Crowd`] has.
#[derive(Clone, Copy, Debug)]
struct Facts {
    newcomer: Newcomer,
    leaver: Leaver,
    victim: Victim,
    waits_for_orders: bool,
    friendly_hits: i32,
    run_once: Option<RunOnce>,
    package_for_fights: Option<usize>,
    rider: Option<usize>,
    current_target: Option<usize>,
    began_fight: bool,
    is_noticed: bool,
    is_swimming: bool,
    is_female: bool,
    /// Whether they are in a scene, and whether it is a conversation that ends with a fight.
    scene: Option<bool>,
    has_woman_face: bool,
    /// Whether they can fight on a side.
    joins: bool,
    distance_squared: f32,
}

/// What the stand-ins see, and what they write down.
#[derive(Default)]
struct Stage {
    addresses: Vec<Object>,
    keys: Vec<ActorKey>,
    facts: Vec<Facts>,
    /// Who stops to fight.
    who: usize,
    groups: Vec<Object>,
    notes: Vec<Note>,
    settings: EntrySettings,
    handles: Vec<u32>,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
}

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(action)
}

/// Nobody in particular.
const NOBODY: usize = usize::MAX;

fn number(who: Object) -> usize {
    stage(|stage| stage.addresses.iter().position(|&address| address == who)).unwrap_or(NOBODY)
}

fn optional(who: Object) -> Option<usize> {
    (who != 0).then(|| number(who))
}

/// Who has a process.
fn thinker(process: Object) -> Object {
    let addresses = stage(|stage| stage.addresses.clone());
    addresses.into_iter().find(|&who| read::<Object>(who, place::PROCESS) == process).unwrap_or(0)
}

fn facts(who: Object) -> Facts {
    stage(|stage| {
        let who = stage.addresses.iter().position(|&address| address == who).expect("somebody from here");
        stage.facts[who]
    })
}

fn did(who: Object, deed: Deed) {
    let who = number(who);
    stage(|stage| stage.notes.push(Note::Did(who, deed)));
}

/// Packages that the game only passes on, by their numbers from 1.
const PACKAGE_COUNT: usize = 4;
const PACKAGE_TYPE: usize = 0x24;

fn packages() -> [Object; PACKAGE_COUNT] {
    /// The type of packages with steps.
    const HAS_STEPS: u8 = 0x12;
    thread_local! {
        static PACKAGES: [Object; PACKAGE_COUNT] = std::array::from_fn(|_| {
            let package = zeroed(0x200);
            write(package, PACKAGE_TYPE, HAS_STEPS);
            package
        });
    }
    PACKAGES.with(|packages| *packages)
}

fn package_link(number: usize) -> Link<Package> {
    Link::new(FormId(number as u32 + 1))
}

/// Somebody's fighter in the game begins like this.
fn make_controller(group: Object) -> Object {
    let controller = zeroed(0x190);
    write(controller, 0x40, group);
    controller
}

fn joins(who: Object, side: SideOf) -> bool {
    let place = number(who);
    stage(|stage| stage.notes.push(Note::Joined(place, side)));
    let joins = facts(who).joins;
    if joins && read::<Object>(who, place::CONTROLLER) == 0 {
        write(who, place::CONTROLLER, make_controller(zeroed(0x180)));
    }
    joins
}

macro_rules! stand_ins {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        fn functions() -> Functions {
            vec![$(($address, $name as *const c_void)),*]
        }
    };
}

stand_ins! {
    // What is asked.
    0x1_40d8_28a0 is_alarmed(who: Object) -> bool { facts(who).newcomer.is_alarmed }
    0x1_40d7_4610 sex(who: Object) -> i32 { facts(who).is_female.into() }
    0x1_40e7_2bb0 run_once(process: Object) -> Object {
        let kind = match facts(thinker(process)).run_once {
            None => return 0,
            Some(RunOnce::UseWeapon) => 16_u8,
            Some(RunOnce::GetUp) => 26,
            Some(RunOnce::Stay) => 39,
            Some(RunOnce::Other) => 3,
        };
        let package = zeroed(0x40);
        write(package, PACKAGE_TYPE, kind);
        package
    }
    0x1_405b_38f0 package_for_fights(_base: Object, who: Object) -> Object {
        facts(who).package_for_fights.map_or(0, |package| packages()[package])
    }
    0x1_40e2_3070 is_swimming(state: Object, _bits: u16) -> bool { facts(state - 0x128).is_swimming }
    0x1_40d7_1ad0 fights_in_water(who: Object) -> bool { facts(who).newcomer.fights_swimmers }
    0x1_40d7_1b00 goes_over_water(_: Object) -> bool { false }
    0x1_40d7_19a0 only_swims(who: Object) -> bool { facts(who).newcomer.only_swims }
    0x1_40da_a580 detection(_player: Object, who: Object, _priority: i32) -> i32 { facts(who).is_noticed.into() }
    0x1_40e0_f3d0 rider(who: Object, to: &mut Object) -> bool {
        let Some(rider) = facts(who).rider else { return false };
        let address = stage(|stage| stage.addresses[rider]);
        write(address, place::COUNT, read::<u32>(address, place::COUNT) + 1);
        *to = address;
        true
    }
    0x1_40e0_fe20 is_passenger(_: Object) -> bool { false }
    0x1_40d7_a5d0 speed(who: Object) -> f32 { if facts(who).newcomer.rooted_reach.is_some() { 0.0 } else { 1.0 } }
    0x1_40d8_9a10 reach(who: Object) -> f32 { facts(who).newcomer.rooted_reach.unwrap_or(1.0) }
    0x1_4040_f6f0 distance(_: Object, whom: Object, _: bool, _: bool, _: bool) -> f32 {
        if whom == 0 { f32::MAX } else { facts(whom).distance_squared }
    }
    0x1_4124_e7f0 shows_dialogue(_camera: Object, _state: i32) -> bool { true }
    0x1_4102_e560 began_fight(group: Object) -> bool {
        stage(|stage| {
            let owner = stage.groups.iter().position(|&other| other == group).unwrap();
            stage.facts[owner].began_fight
        })
    }
    0x1_405a_5510 is_enemy_of_player(faction: Object) -> bool { faction / 0x100 % 3 == 0 }
    0x1_40eb_5ce0 who_obeys(_player: Object) -> Object {
        stage(|stage| {
            let obeys = stage.facts.iter().position(|facts| facts.newcomer.obeys_player);
            obeys.map_or(0, |who| stage.addresses[who])
        })
    }
    0x1_40da_3820 confidence(who: Object) -> i32 { facts(who).newcomer.confidence as i32 }
    0x1_40da_74b0 takes_orders(who: Object, _: bool) -> bool { facts(who).leaver.takes_orders }
    0x1_40e2_adb0 is_alert(process: Object) -> bool { facts(thinker(process)).leaver.is_alert }
    0x1_40d7_1fa0 is_essential(who: Object, _: bool) -> bool { facts(who).leaver.is_essential }
    0x1_40da_8e60 current_package(_: Object) -> Object { packages()[0] }
    0x1_40df_90e0 regeneration_delay(_: Object, _: Object) -> f32 { 1.0 }
    // Actions are where the game has them among its default objects.
    0x1_4006_b2a0 default_objects() -> *const usize {
        static ACTIONS: [usize; 0x200] = {
            let mut actions = [0; 0x200];
            let mut index = 0;
            while index < actions.len() {
                actions[index] = index * 8;
                index += 1;
            }
            actions
        };
        ACTIONS.as_ptr()
    }

    // What is done.
    0x1_40e7_00a0 put_armor_on(process: Object, _who: Object, _: bool) {
        let delay = stage(|stage| stage.settings.armor_delay);
        did(thinker(process), Deed::PutArmorOn(delay));
    }
    0x1_40d8_7870 hate_player(who: Object, _: bool) { did(who, Deed::HatePlayer); }
    0x1_40e3_58c0 stop_idle(_process: Object, who: Object, _: bool, _: bool) { did(who, Deed::StopIdle); }
    0x1_40e7_8cc0 show(_process: Object, who: Object, name: Object) -> bool {
        let name = name_at(name);
        let is_known = !name.starts_with("Female") || facts(who).has_woman_face;
        let who = number(who);
        stage(|stage| stage.notes.push(Note::Showed(who, name)));
        is_known
    }
    0x1_40e7_a900 interrupt(process: Object, who: Object, package: Object, target: Object) {
        write(process, process::PACKAGE, package);
        let package = packages().iter().position(|&other| other == package).unwrap();
        // The key of the target is not known here, so its number is noted in the key's place.
        did(who, Deed::Interrupt(package_link(package), optional(target).map(key_of)));
    }
    0x1_40e3_cc70 walk(process: Object) { did(thinker(process), Deed::Walk); }
    0x1_40e3_78f0 calm_down(process: Object, _: bool) { did(thinker(process), Deed::CalmDown); }
    0x1_40e3_07b0 run_package(_process: Object, who: Object, _: bool, _: bool, _: f32) { did(who, Deed::RunPackage); }
    0x1_40ef_bc40 fight_with_player(_player: Object, who: Object) { did(who, Deed::FightWithPlayer); }
    0x1_40ea_38b0 end_dialogue_camera(_player: Object, _: bool, _: bool) {
        stage(|stage| stage.notes.push(Note::Did(NOBODY, Deed::EndDialogueCamera)));
    }
    0x1_40e2_a4f0 set_aggressor(process: Object, is_so: bool) { did(thinker(process), Deed::SetAggressor(is_so)); }
    0x1_40d8_e290 take_weapon(who: Object) { did(who, Deed::TakeWeapon); }
    0x1_40d8_a3b0 drop_order(who: Object, _: bool, _: bool) { did(who, Deed::DropOrder); }
    0x1_40eb_5da0 forget_order(_player: Object, _: Object) {}
    0x1_40e3_b720 flee(_process: Object, who: Object, target: Object) {
        did(who, Deed::Flee(key_of(number(target))));
    }
    0x1_40d8_92e0 end_interruption(who: Object, _: bool) { did(who, Deed::EndInterruption); }
    0x1_40e7_2c50 drop_run_once(_process: Object, who: Object) { did(who, Deed::DropRunOnce); }
    0x1_40e6_fbc0 leave_furniture(_process: Object, who: Object, _: i32) { did(who, Deed::LeaveFurniture); }
    0x1_4108_4ca0 join_group(_manager: Object, who: Object, group: Object) -> bool {
        let owner = stage(|stage| stage.groups.iter().position(|&other| other == group)).unwrap();
        joins(who, SideOf::With(owner))
    }
    0x1_4108_4ba0 fight_target(_manager: Object, who: Object, target: Object) -> bool {
        joins(who, SideOf::Against(number(target)))
    }
    0x1_4058_d890 tell_scene(_scene: Object, who: Object, _: u32, _: bool) { did(who, Deed::TellScene); }
    0x1_40ca_3f50 close_menu(_menu: Object, who: Object, _: Object, _: bool) { did(who, Deed::CloseDialogueMenu); }
    0x1_40e4_5650 look_away(_process: Object, who: Object, _: bool) { did(who, Deed::LookAway); }
    0x1_40e0_4fb0 animate(who: Object, action: usize, _target: Object) -> bool {
        let deed = match action {
            0x4c8 => Deed::BeginAnimation,
            0x4d0 => Deed::EndAnimation,
            _ => unreachable!("an action that nobody knows: {action:#x}"),
        };
        did(who, deed);
        true
    }
    0x1_4089_de40 add_target(controller: Object, target: Object) {
        let addresses = stage(|stage| stage.addresses.clone());
        let who = addresses.into_iter().find(|&who| read::<Object>(who, place::CONTROLLER) == controller);
        did(who.unwrap(), Deed::AddTarget(key_of(number(target))));
    }
    0x1_40d8_a6d0 drop_fetched(who: Object) { did(who, Deed::DropFetched); }

    0x1_40e4_3f50 let_player_go(_process: Object, _: i32) {
        stage(|stage| stage.notes.push(Note::Did(NOBODY, Deed::LetPlayerGo)));
    }
    0x1_40e2_a1e0 keep_weapon(process: Object, seconds: f32) {
        did(thinker(process), Deed::KeepWeapon(seconds));
    }
    0x1_40ef_bc20 leave_players_fight(_player: Object, who: Object) { did(who, Deed::LeavePlayersFight); }
    0x1_4089_cc70 end_fight(controller: Object) {
        let addresses = stage(|stage| stage.addresses.clone());
        let who = addresses.into_iter().find(|&who| read::<Object>(who, place::CONTROLLER) == controller);
        did(who.unwrap(), Deed::EndFight);
    }
    0x1_41b0_f2e0 free(_manager: Object, _what: Object, _: bool) {}
    0x1_40d7_a370 recover(who: Object) { did(who, Deed::Recover); }
    0x1_40df_e540 announce(who: Object, state: i32) {
        assert_eq!(state, 0);
        did(who, Deed::AnnounceEnd);
    }
    0x1_4071_8fa0 interrupt_kind(_package: Object) -> i32 {
        /// What a package has that interrupts others at the beginning of a fight.
        const FOR_FIGHTS: i32 = 4;
        stage(|stage| if stage.facts[stage.who].leaver.was_interrupted { FOR_FIGHTS } else { 1 })
    }
    0x1_40d7_f980 choose_package(who: Object, _: bool, _: bool) { did(who, Deed::ChoosePackage); }
    0x1_40e4_7140 delay_healing(process: Object, _value: Object, _seconds: f32) {
        did(thinker(process), Deed::DelayHealing);
    }
    0x1_40e4_5570 look_from_target(_process: Object, who: Object) { did(who, Deed::LookAwayFromTarget); }
    0x1_40db_94f0 restore_face(who: Object) { did(who, Deed::RestoreFace); }
    0x1_40d7_3a00 body(who: Object) -> Object {
        did(who, Deed::FreeBody);
        0
    }

    // What comes of an attack.
    0x1_40d7_3f50 is_ghost(who: Object) -> bool { facts(who).victim.is_ghost }
    0x1_40c6_b820 lose_calm(magic: Object, archetype: i32, _: bool) {
        const CALM: i32 = 6;
        assert_eq!(archetype, CALM);
        did(magic - 0x110, Deed::LoseCalm);
    }
    0x1_4008_a950 forget_hits(extra: Object) { did(owner_of(extra), Deed::ForgetFriendlyHits); }
    0x1_4008_a850 count_hit(extra: Object) -> i32 { facts(owner_of(extra)).friendly_hits }
    0x1_40d7_2c90 is_silent(who: Object, _behavior: i32) -> bool { facts(who).victim.is_silent }
    0x1_4102_2e80 complain(_: Object, who: Object, about: Object, _: i32, line: i32, _: bool, _: f32) -> bool {
        const FRIENDLY_FIRE: i32 = 0x1c;
        assert_eq!(line, FRIENDLY_FIRE);
        did(who, Deed::Complain(key_of(number(about))));
        true
    }
    0x1_4047_ed20 owner(who: Object) -> Object {
        // Half of them belong to a faction, and others to a person.
        const TYPE: usize = 0x1a;
        const FACTION: u8 = 0xe;
        if !facts(who).victim.has_owner { return 0 }
        let owner = zeroed(0x40);
        write(owner, TYPE, if number(who) % 2 == 0 { FACTION } else { 0x2d });
        OWNED.set(who);
        owner
    }
    0x1_40f0_8030 owner_in_faction(_lists: Object, to: &mut u32, _: Object, _: bool, _: bool) -> &mut u32 {
        find_owner(to)
    }
    0x1_40f0_8160 owner_near(_lists: Object, to: &mut u32, _: Object, _: bool) -> &mut u32 { find_owner(to) }
    0x1_40d8_4a60 report_trespass(attacker: Object, who: Object, _owner: Object, _: i32) {
        did(who, Deed::ReportTrespass(key_of(number(attacker))));
    }
    0x1_40d8_3c20 report_attack(who: Object, attacker: Object, is_minor: bool) {
        did(who, Deed::ReportAttack { attacker: key_of(number(attacker)), is_minor });
    }
    0x1_40ca_6ce0 can_fight_seated(_: Object) -> bool { false }
    0x1_4002_4370 is_on_mount(_: Object) -> bool { false }
    0x1_409c_b1f0 is_power_armor(_: Object) -> bool { false }
    0x1_40db_4f80 is_on_flying_mount(_: Object) -> bool { false }
    0x1_40e0_eaa0 get_up(who: Object, at_once: bool, _: bool, _: bool) {
        assert!(!at_once);
        did(who, Deed::GetUpAtOnce);
    }
    0x1_40d8_a610 waits_for_orders(who: Object) -> bool { facts(who).waits_for_orders }
    0x1_4014_a0d0 remember_player(_data: Object, _: i32) {
        // People can share a base, which does not say whom it is about.
        stage(|stage| stage.notes.push(Note::Did(NOBODY, Deed::RememberPlayer)));
    }
    0x1_4089_d990 take_hit(controller: Object, attacker: Object, _effect: Object) {
        let addresses = stage(|stage| stage.addresses.clone());
        let who = addresses.into_iter().find(|&who| read::<Object>(who, place::CONTROLLER) == controller);
        did(who.unwrap(), Deed::TakeHit(key_of(number(attacker))));
    }
}

/// Who has a list of extra data.
fn owner_of(extra: Object) -> Object {
    const EXTRA: usize = 0x100;
    let addresses = stage(|stage| stage.addresses.clone());
    addresses.into_iter().find(|&who| read::<Object>(who, EXTRA) == extra).unwrap()
}

thread_local! {
    /// Whose owner was asked for last.
    static OWNED: std::cell::Cell<Object> = const { std::cell::Cell::new(0) };
}

/// Gives the handle of an owner who is near, or of nobody.
fn find_owner(to: &mut u32) -> &mut u32 {
    let is_near = facts(OWNED.get()).victim.is_owner_near;
    *to = if is_near { stage(|stage| stage.handles[0]) } else { 0 };
    to
}

// Each of these has a function in the tables of actors and of the player.

extern "win64" fn is_dead(who: Object, with_down: bool) -> bool {
    let (is_known, facts) = (number(who) != NOBODY, facts(who));
    is_known && (facts.leaver.is_dead || with_down && facts.newcomer.life == LifeState::EssentialDown)
}

extern "win64" fn model(who: Object) -> Object {
    usize::from(facts(who).newcomer.has_body)
}

extern "win64" fn stop_talking(who: Object) {
    did(who, Deed::StopTalking);
}

extern "win64" fn set_in_combat(who: Object, is_so: bool) {
    did(who, if is_so { Deed::EnterCombat } else { Deed::LeaveCombat });
}

extern "win64" fn break_off_line(who: Object, _: bool) {
    did(who, Deed::BreakOffLine);
}

extern "win64" fn seat(state: Object) -> i32 {
    /// Somebody sits.
    const SEATED: i32 = 3;
    if facts(state - 0x128).victim.has_to_get_up { SEATED } else { 0 }
}

extern "win64" fn scene(who: Object) -> Object {
    let Some(ends) = facts(who).scene else { return 0 };
    let scene = zeroed(0x100);
    /// That a fight ends it, and that it is a conversation with the player.
    const PLACES: [(usize, u32); 2] = [(0x28, 1 << 2), (0xb8, 1 << 5)];
    for (place, bit) in PLACES {
        write(scene, place, if ends { bit } else { 0 });
    }
    scene
}

/// Where the tables of actors have these.
const OWN_FUNCTIONS: [(usize, *const c_void); 6] = [
    (0x2e0, scene as *const c_void),
    (0x460, model as *const c_void),
    (0x600, is_dead as *const c_void),
    (0x7b0, stop_talking as *const c_void),
    (0x308, break_off_line as *const c_void),
    (0x838, set_in_combat as *const c_void),
];

/// The text of a name of the game.
fn name_at(name: Object) -> String {
    const TEXT: usize = 0x1_41b4_1fe0;
    // SAFETY: the signature of the original, which gives the text of a name.
    let text = unsafe {
        let text: unsafe extern "win64" fn(Object) -> *const u8 = std::mem::transmute(TEXT);
        text(name)
    };
    // SAFETY: a text that ends with a zero.
    unsafe { f4_oracle::game::text(text) }
}

/// The key of somebody, by their place.
fn key_of(place: usize) -> ActorKey {
    stage(|stage| stage.keys[place])
}

/// Addresses of functions of the game, and what stands in for each.
pub type Functions = Vec<(usize, *const c_void)>;

/// Runs `action` while the game uses all of these in place of its own functions.
pub fn with_stand_ins<R>(game: *mut Game, functions: &[(usize, *const c_void)], action: &mut dyn FnMut() -> R) -> R {
    let Some(((address, function), rest)) = functions.split_first() else { return action() };
    // SAFETY: the caller has the game for itself, and uses nothing but its functions meanwhile. The stand-ins have the
    // signatures of the originals.
    unsafe { (*game).with_replaced(*address, *function, |_| with_stand_ins(game, rest, action)) }
}

/// Our side of a beginning or an end.
struct Ours<'a> {
    crowd: &'a mut Crowd,
    facts: Vec<Facts>,
    notes: Vec<Note>,
}

impl Ours<'_> {
    fn facts(&self, who: ActorKey) -> &Facts {
        &self.facts[self.crowd.place(who)]
    }
}

impl Society for Ours<'_> {
    fn player(&self) -> ActorKey {
        self.crowd.player()
    }
    fn person(&self, who: ActorKey) -> Person {
        self.crowd.person(who)
    }
    fn reaction(&self, who: ActorKey, whom: ActorKey) -> FightReaction {
        self.crowd.reaction(who, whom)
    }
    fn commander(&self, who: ActorKey) -> Option<ActorKey> {
        self.crowd.commander(who)
    }
    fn is_fighting(&self, who: ActorKey, whom: ActorKey) -> bool {
        self.crowd.is_fighting(who, whom)
    }
    fn targets(&self, who: ActorKey) -> Vec<ActorKey> {
        self.crowd.targets(who)
    }
    fn is_resisted_by_player(&self, who: ActorKey) -> bool {
        self.crowd.is_resisted_by_player(who)
    }
    fn is_player_escaping(&self) -> bool {
        self.crowd.is_player_escaping()
    }
    fn is_alarm_over(&self) -> bool {
        self.crowd.is_alarm_over()
    }
    fn with_perks(&self, who: ActorKey, whom: ActorKey, attacks: bool) -> bool {
        self.crowd.with_perks(who, whom, attacks)
    }
}

impl Arena for Ours<'_> {
    fn newcomer(&self, who: ActorKey) -> Newcomer {
        self.facts(who).newcomer
    }
    fn opponent(&self, _: ActorKey, target: ActorKey) -> Opponent {
        let facts = self.facts(target);
        Opponent {
            attention: Some(facts.newcomer.attention),
            is_swimming: facts.is_swimming,
            distance_squared: facts.distance_squared,
        }
    }
    fn run_once(&self, who: ActorKey) -> Option<RunOnce> {
        self.facts(who).run_once
    }
    fn package_for_fights(&self, who: ActorKey) -> Option<Link<Package>> {
        self.facts(who).package_for_fights.map(package_link)
    }
    fn is_female(&self, who: ActorKey) -> bool {
        self.facts(who).is_female
    }
    fn rider(&self, who: ActorKey) -> Option<ActorKey> {
        Some(self.crowd.keys[self.facts(who).rider?])
    }
    fn riders(&self, _: ActorKey) -> Vec<ActorKey> {
        Vec::new()
    }
    fn group(&self, who: ActorKey) -> Option<GroupId> {
        let who = self.crowd.place(who);
        self.crowd.people[who].targets.as_ref().map(|_| GroupId(who as u32))
    }
    fn began_fight(&self, GroupId(group): GroupId) -> bool {
        self.facts[group as usize].began_fight
    }
    fn current_target(&self, who: ActorKey) -> Option<ActorKey> {
        Some(self.crowd.keys[self.facts(who).current_target?])
    }
    fn count_against_player(&self) -> usize {
        self.crowd.people[0].targets.as_ref().map_or(0, Vec::len)
    }
    fn is_noticed_by_player(&mut self, who: ActorKey) -> bool {
        self.facts(who).is_noticed
    }
    fn scene(&self, who: ActorKey) -> Option<bool> {
        self.facts(who).scene
    }
    fn join(&mut self, who: ActorKey, side: Side) -> bool {
        let who = self.crowd.place(who);
        let side = match side {
            Side::With(GroupId(group)) => SideOf::With(group as usize),
            Side::Against(target) => SideOf::Against(self.crowd.place(target)),
        };
        self.notes.push(Note::Joined(who, side));
        let joins = self.facts[who].joins;
        let someone = &mut self.crowd.people[who];
        if joins && someone.targets.is_none() {
            someone.targets = Some(Vec::new());
            someone.person.is_in_combat = true;
            self.facts[who].newcomer.is_fighting = true;
        }
        joins
    }
    fn show_expression(&mut self, who: ActorKey, name: &str) -> bool {
        self.notes.push(Note::Showed(self.crowd.place(who), name.to_owned()));
        !name.starts_with("Female") || self.facts(who).has_woman_face
    }
    fn act(&mut self, who: ActorKey, deed: Deed) {
        if let Deed::Interrupt(package, _) = deed {
            let who = self.crowd.place(who);
            self.facts[who].newcomer.package = Some(package);
        }
        let who = match deed {
            // The original only writes a number for these. The tests look at it.
            Deed::SetErrandAside | Deed::NoteScene => return,
            Deed::EndDialogueCamera | Deed::LetPlayerGo | Deed::RememberPlayer => NOBODY,
            _ => self.crowd.place(who),
        };
        self.notes.push(Note::Did(who, deed));
    }
}

impl Assault for Ours<'_> {
    fn victim(&self, who: ActorKey) -> Victim {
        self.facts(who).victim
    }
    fn thinks(&self, _: ActorKey) -> bool {
        true
    }
    fn waits_for_orders(&self, who: ActorKey) -> bool {
        self.facts(who).waits_for_orders
    }
    fn count_friendly_hit(&mut self, who: ActorKey) -> i32 {
        self.facts(who).friendly_hits
    }
}

/// How somebody is beyond what the crowd knows, and what the game has of it.
fn make_up(crowd: &mut Crowd, who: usize, random: &mut Random) -> Facts {
    let count = crowd.people.len();
    let other = |random: &mut Random| random.below(count as u32) as usize;
    let attention = match random.below(8) {
        0 => Attention::Low,
        1 => Attention::MiddleLow,
        2 | 3 => Attention::MiddleHigh,
        _ => Attention::High,
    };
    let attention = if who == 0 { Attention::High } else { attention };
    let mut is = |percent: u32| random.below(100) < percent;
    let person = crowd.people[who].person;
    let life = match (person.is_dead, is(5), is(5), is(8), is(5)) {
        (true, ..) => LifeState::Dead,
        (_, true, ..) => LifeState::Restrained,
        (_, _, true, ..) => LifeState::Unconscious,
        (_, _, _, true, _) => LifeState::EssentialDown,
        (_, _, _, _, true) => LifeState::Dying,
        _ => LifeState::Alive,
    };
    let counts_as_dead = is(4);
    let is_fighting = crowd.people[who].targets.is_some();
    let newcomer = Newcomer {
        attention,
        life,
        is_dead: person.is_dead || counts_as_dead || life == LifeState::EssentialDown,
        is_arrested: attention == Attention::High && is(5),
        is_alarmed: is(60),
        has_body: is(70),
        is_fighting: who != 0 && is_fighting,
        ignores_fights: is(20),
        rooted_reach: is(15).then_some(100.0),
        confidence: if is(50) { 0.0 } else { 1.0 },
        is_peaceful: is(40),
        fights_swimmers: is(60),
        only_swims: is(15),
        is_mount: false,
        swims_without_armor: attention == Attention::High && is(20),
        has_radii: person.territory.attack_radii.is_some(),
        obeys_player: false,
        faction_hates_player: false,
        package: None,
        has_empty_hands: is(40),
    };
    let leaver = Leaver {
        is_fighting: newcomer.is_fighting,
        life,
        is_dead: person.is_dead,
        thinks: true,
        is_after_player: is(50),
        takes_orders: is(50),
        is_alert: is(40),
        stays_down: is(30),
        is_essential: is(50),
        was_interrupted: is(50),
    };
    let victim = Victim {
        is_ghost: is(5),
        ignores_friendly_hits: is(15),
        forgives_once: is(20),
        is_silent: is(30),
        has_owner: is(25),
        is_owner_near: is(50),
        has_to_get_up: is(30) && !matches!(life, LifeState::Restrained | LifeState::Unconscious),
        is_in_kill_move: is(15),
    };
    let waits_for_orders = is(30);
    let scene = is(40).then(|| is(50));
    let (has_rider, has_package_for_fights, has_package, has_run_once) = (is(8), is(40), is(85), is(50));
    Facts {
        newcomer: Newcomer {
            package: has_package.then(|| package_link(random.below(PACKAGE_COUNT as u32) as usize)),
            ..newcomer
        },
        leaver,
        victim,
        waits_for_orders,
        friendly_hits: random.integer_between(1, 5),
        run_once: has_run_once
            .then(|| [RunOnce::UseWeapon, RunOnce::GetUp, RunOnce::Stay, RunOnce::Other][random.below(4) as usize]),
        package_for_fights: has_package_for_fights.then(|| random.below(PACKAGE_COUNT as u32) as usize),
        // Nobody rides on somebody who rides on them.
        rider: (has_rider && who > 1).then(|| 1 + random.below(who as u32 - 1) as usize),
        current_target: newcomer.is_fighting.then(|| other(random)),
        began_fight: random.below(2) == 0,
        is_noticed: random.below(2) == 0,
        is_swimming: random.below(4) == 0,
        is_female: random.below(2) == 0,
        scene,
        has_woman_face: random.below(2) == 0,
        joins: random.below(5) != 0,
        distance_squared: random.between(0.0, 30_000.0),
    }
}

/// Who attacks how many of the player's, and what each has to know of the player.
fn fill_game(crowd: &Crowd, facts: &[Facts]) {
    for (who, facts) in facts.iter().enumerate() {
        let address = crowd.address(who);
        let process: Object = read(address, place::PROCESS);
        let Newcomer { attention, .. } = facts.newcomer;
        write(process, process::LEVEL, attention as u8);
        let life = u32::from(facts.newcomer.life.number()) << 17;
        write(address, place::POSTURE, read::<u32>(address, place::POSTURE) & !0x1e_0000 | life);
        let is_marked_dead = facts.newcomer.is_dead && !facts.leaver.is_dead;
        let is_marked_dead = is_marked_dead && facts.newcomer.life != LifeState::EssentialDown;
        let in_scene = 1 << 3;
        let flags = read::<u32>(address, place::FLAGS) | u32::from(is_marked_dead) << 11 | in_scene;
        write(address, place::FLAGS, flags);
        let others = u32::from(facts.leaver.stays_down) << 5 | u32::from(facts.victim.is_in_kill_move) << 14;
        write(address, place::OTHER_FLAGS, read::<u32>(address, place::OTHER_FLAGS) & !(1 << 5 | 1 << 14) | others);
        write(address, MORE_FLAGS, u32::from(facts.victim.forgives_once) << 3);
        let form_flags = read::<u32>(address, place::FORM_FLAGS) & !(1 << 20);
        write(address, place::FORM_FLAGS, form_flags | u32::from(facts.victim.ignores_friendly_hits) << 20);

        /// Where the process has whether fights are ignored, the changed flags of the package, and its target.
        const IGNORES_FIGHTS: usize = 0xe1;
        const PACKAGE_FLAGS: usize = 0x3c;
        write(process, IGNORES_FIGHTS, facts.newcomer.ignores_fights);
        let package = facts.newcomer.package.map_or(0, |package| packages()[package.id.0 as usize - 1]);
        write(process, process::PACKAGE, package);
        write(process, PACKAGE_FLAGS, u32::from(facts.newcomer.has_empty_hands) << 21);
        write(process, ERRAND, ERRANDS);

        let high: Object = read(process, process::HIGH);
        const IS_ARRESTED: usize = 0x581;
        const SWIMS_WITHOUT_ARMOR: usize = 0x57a;
        write(high, IS_ARRESTED, facts.newcomer.is_arrested);
        write(high, SWIMS_WITHOUT_ARMOR, facts.newcomer.swims_without_armor);
        if attention != Attention::High {
            write(process, process::HIGH, 0_usize);
        }
        if matches!(attention, Attention::MiddleLow | Attention::Low) {
            write(process, process::MIDDLE, 0_usize);
        }

        const RACE: usize = 0x418;
        const RACE_FLAGS: usize = 0x1d8;
        let race = zeroed(0x700);
        write(race, RACE_FLAGS, u32::from(facts.newcomer.is_peaceful) << 1);
        write(address, RACE, race);
        let controller: Object = read(address, place::CONTROLLER);
        if who != 0 && controller != 0 {
            const TARGET: usize = 0x6c;
            write(controller, TARGET, facts.current_target.map_or(0, |target| crowd.handle(target)));
        }
    }
}

/// Where an actor has whether their fight ended in a scene.
const MORE_FLAGS: usize = 0x440;
/// Where a process has what somebody is about to fetch, and what they fetch after a fight.
const ERRAND: usize = 0x88;
/// Two things that are only passed on.
const ERRANDS: [usize; 2] = [0x5151, 0x5252];

/// A crowd with all that is known of each.
fn crowd(random: &mut Random) -> (Crowd, Vec<Facts>) {
    let mut crowd = Crowd::new(random);
    let mut facts: Vec<_> = (0..crowd.people.len()).map(|who| make_up(&mut crowd, who, random)).collect();
    if random.below(2) == 0 {
        facts[1 + random.below(crowd.people.len() as u32 - 1) as usize].newcomer.obeys_player = true;
    }
    for (someone, facts) in crowd.people.iter_mut().zip(&facts) {
        // Only those who are near know who commands them, and only the nearest whether somebody arrests them.
        let attention = facts.newcomer.attention;
        someone.is_near = attention == Attention::High;
        if attention != Attention::High {
            (someone.person.is_being_arrested, someone.person.territory.is_open) = (false, false);
        }
        if matches!(attention, Attention::MiddleLow | Attention::Low) {
            (someone.commander, someone.person.is_set_against_player) = (None, false);
        }
        someone.person.territory.is_ignored_by_package &= facts.newcomer.package.is_some();
    }
    crowd.fill_game();
    for (who, facts) in facts.iter_mut().enumerate().skip(1) {
        facts.newcomer.faction_hates_player =
            crowd.crime_faction(who).is_some_and(is_enemy_of_player);
    }
    fill_game(&crowd, &facts);
    let group = |who: usize| {
        let address = crowd.address(who);
        if who == 0 {
            return read(address, place::GROUP_OF_PLAYER);
        }
        let controller: Object = read(address, place::CONTROLLER);
        if controller == 0 { 0 } else { read(controller, 0x40) }
    };
    STAGE.set(Stage {
        addresses: (0..facts.len()).map(|who| crowd.address(who)).collect(),
        keys: crowd.keys.clone(),
        handles: (0..facts.len()).map(|who| crowd.handle(who)).collect(),
        groups: (0..facts.len()).map(group).collect(),
        facts: facts.clone(),
        ..Stage::default()
    });
    (crowd, facts)
}

/// All functions that stand in for others while somebody begins or stops to fight.
fn all_functions(crowd: &Crowd) -> Functions {
    let mut all = functions();
    for who in [0, 1] {
        /// Where an actor has the part that says how they move, and that its function for where they sit.
        const STATE: usize = 0x128;
        const SEAT: usize = 0x120;
        let own = OWN_FUNCTIONS.map(|(place, function)| (read(read(crowd.address(who), 0), place), function));
        let seat = (read(read(crowd.address(who), STATE), SEAT), seat as *const c_void);
        for (address, function) in own.into_iter().chain([seat]) {
            if all.iter().all(|&(other, _)| other != address) {
                all.push((address, function));
            }
        }
    }
    all
}

/// Runs ours and then the game's with all stand-ins, and gives what each did.
fn both<A: PartialEq + std::fmt::Debug>(
    crowd: &mut Crowd,
    facts: &[Facts],
    ours: impl Fn(&mut Ours<'_>) -> A,
    theirs: impl Fn(&Game) -> A,
) -> [(A, Vec<Note>); 2] {
    crowd.pass_time();
    let functions = all_functions(crowd);
    let pointer: *mut Game = &mut *crowd.town.game;
    with_stand_ins(pointer, &functions, &mut || {
        // Ours goes first, and asks the game itself what people think of the player.
        let mut our_side = Ours { crowd, facts: facts.to_vec(), notes: Vec::new() };
        let answer = ours(&mut our_side);
        let ours = (answer, our_side.notes);
        // SAFETY: nobody else uses the game now.
        let answer = theirs(unsafe { &*pointer });
        [ours, (answer, stage(|stage| std::mem::take(&mut stage.notes)))]
    })
}

/// Counts what happened, by its name.
#[derive(Default)]
struct Counts(std::collections::BTreeMap<String, u32>);

impl Counts {
    fn add(&mut self, notes: &[Note]) {
        for note in notes {
            let name = match note {
                Note::Did(_, deed) => format!("{deed:?}").split(['(', ' ']).next().unwrap().to_owned(),
                Note::Joined(_, side) => format!("{side:?}").split('(').next().unwrap().to_owned(),
                Note::Showed(..) => "Showed".to_owned(),
            };
            *self.0.entry(name).or_default() += 1;
        }
    }

    /// Makes sure that none of this is rare, which would prove little.
    fn assert_common(&self, kinds: usize, least: u32) {
        assert_eq!(self.0.len(), kinds, "{:?}", self.0);
        assert!(self.0.values().all(|&count| count >= least), "{:?}", self.0);
    }
}

#[test]
#[ignore = "needs the game's files"]
fn the_same_people_begin_to_fight() {
    let mut counts = Counts::default();
    let cases = cases(3_000);
    for seed in 0..cases {
        let random = &mut Random::new(seed);
        let (mut crowd, facts) = crowd(random);
        let count = facts.len() as u32;
        let settings: EntrySettings = crowd.town.game.settings(if seed % 2 == 0 { 0 } else { seed });
        stage(|stage| stage.settings = settings);
        let who = 1 + random.below(count - 1) as usize;
        let [target, ally] = [3, 1].map(|odds| {
            let other = random.below(count) as usize;
            (random.below(4) < odds && other != who).then_some(other)
        });
        let address = |who: Option<usize>| who.map_or(0, |who| crowd.address(who));
        let arguments = [Some(who), target, ally].map(address);
        let process: Object = read(arguments[0], place::PROCESS);
        let keys = [target, ally].map(|who| who.map(|who| crowd.keys[who]));
        let [ours, theirs] = both(
            &mut crowd,
            &facts,
            |ours| enter(ours.crowd.keys[who], keys[0], keys[1], ours, &settings),
            |game| {
                let [who, target, ally] = arguments;
                call!(game, 0x1_40e3_b430, fn(Object, Object, Object, Object) -> bool, process, who, target, ally)
            },
        );
        assert_eq!(ours, theirs, "seed {seed}: {who} against {target:?} with {ally:?}: {facts:#?}");
        // Nobody begins to fetch anything else when the fight begins.
        let has_set_aside = ours.1.contains(&Note::Did(who, Deed::StopTalking));
        let errands = if has_set_aside { [0, ERRANDS[0]] } else { ERRANDS };
        assert_eq!(read::<[usize; 2]>(process, ERRAND), errands, "seed {seed}");
        counts.add(&ours.1);
    }
    counts.assert_common(26, cases / 600);
}

#[test]
#[ignore = "needs the game's files"]
fn fights_end_the_same_way() {
    let mut counts = Counts::default();
    let cases = cases(3_000);
    for seed in 0..cases {
        let random = &mut Random::new(seed);
        let (mut crowd, mut facts) = crowd(random);
        let settings: EntrySettings = crowd.town.game.settings(if seed % 2 == 0 { 0 } else { seed });
        let who = 1 + random.below(facts.len() as u32 - 1) as usize;
        let address = crowd.address(who);
        /// Where a process has what the package is about.
        const PACKAGE_TARGET: usize = 0xbc;
        let process: Object = read(address, place::PROCESS);
        let after = if facts[who].leaver.is_after_player { 0 } else { who };
        write(process, PACKAGE_TARGET, crowd.handle(after));
        if random.below(10) == 0 {
            facts[who].leaver.thinks = false;
            crowd.people[who].commander = None;
            write(address, place::PROCESS, 0_usize);
        }
        stage(|stage| {
            (stage.facts, stage.who) = (facts.clone(), who);
        });
        let leaver = facts[who].leaver;
        let [ours, theirs] = both(
            &mut crowd,
            &facts,
            |ours| end(ours.crowd.keys[who], &leaver, ours, &settings),
            |game| call!(game, 0x1_40df_f4d0, fn(Object), address),
        );
        assert_eq!(ours, theirs, "seed {seed}: {who}: {leaver:#?} {:?}", crowd.people[who]);
        let is_in_scene = crowd.people[who].person.is_in_combat && facts[who].scene.is_some();
        assert_eq!(read::<u32>(address, MORE_FLAGS) & 1 << 14, u32::from(is_in_scene) << 14, "seed {seed}");
        assert_eq!(read::<Object>(address, place::CONTROLLER), 0);
        counts.add(&ours.1);
    }
    counts.assert_common(14, cases / 600);
}

#[test]
#[ignore = "needs the game's files"]
fn the_same_people_mind_attacks() {
    let mut counts = Counts::default();
    let cases = cases(6_000);
    for seed in 0..cases {
        let random = &mut Random::new(seed);
        let (mut crowd, facts) = crowd(random);
        let count = facts.len() as u32;
        let settings = {
            let seed = if seed % 2 == 0 { 0 } else { seed };
            let game = &crowd.town.game;
            AssaultSettings { forgiveness: game.settings(seed), entry: game.settings(seed) }
        };
        stage(|stage| stage.settings = settings.entry);
        let [who, attacker] = [random.below(count), if random.below(2) == 0 { 0 } else { random.below(count) }];
        let [who, attacker] = [who, attacker].map(|who| who as usize);
        let [address, attacker_address] = [who, attacker].map(|who| crowd.address(who));
        let means = Means { is_harmless: random.below(10) == 0, is_minor: random.below(3) == 0 };
        /// Where a weapon has its flags, which both of these are among.
        const WEAPON_FLAGS: usize = 0x2a8;
        let weapon = zeroed(0x400);
        write(weapon, WEAPON_FLAGS, u32::from(means.is_harmless) << 12 | u32::from(means.is_minor) << 4);
        let instance: [usize; 2] = [weapon, 0];
        let keys = [who, attacker].map(|who| crowd.keys[who]);
        let [ours, theirs] = both(
            &mut crowd,
            &facts,
            |ours| be_attacked(keys[0], keys[1], means, ours, &settings),
            |game| {
                call!(
                    game,
                    0x1_40e0_5300,
                    fn(Object, Object, *const [usize; 2], Object),
                    address,
                    attacker_address,
                    &raw const instance,
                    0
                );
            },
        );
        assert_eq!(ours, theirs, "seed {seed}: {who} by {attacker} with {means:?}: {facts:#?} {:#?}", crowd.people);
        counts.add(&ours.1);
    }
    counts.assert_common(35, cases / 600);
}
