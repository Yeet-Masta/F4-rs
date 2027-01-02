//! The game's menu: what stands for the rest of the game around it, and how the test reaches it.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::{CStr, c_char, c_void},
};

use f4_oracle::{game::Game, shading::Memory};
use f4_ui::{Calls, Movie, Value, menus::vats::Celebration};
use glam::Vec3;

use super::{
    Address, call,
    flash::{Raw, Running},
    kept,
    owned::GameWeapon,
    read,
    world::{PEOPLE, RESISTANCES, THING, bodies_of_game, planned_line, weapons, world},
    write, zeros,
};

/// Parts of `VATSMenu`.
mod menu {
    pub const ROOT_VALUE: usize = 0x20;
    pub const MOVIE: usize = 0x40;
    /// The object that does all the work.
    pub const OBJECT: usize = 0xe8;
}

/// Parts of that object, `VatsMenuObj`.
pub mod object {
    pub const HANDLER: usize = 0x108;
    /// The parts of the target.
    pub const PARTS: usize = 0x318;
    pub const PART_COUNT: usize = 0x698;
    pub const SIZE_OF_PART: usize = 0x38;
    /// The place of the chosen target.
    pub const TARGET: usize = 0x1230;
    pub const PART: usize = 0x1234;
    pub const STATE: usize = 0x1238;
    /// How the picture changes.
    pub const PICTURE: usize = 0x1240;
    /// The news about perks that the HUD wants to have shown here.
    pub const CELEBRATION: usize = 0x1540;
}

/// Where the player has what.
mod player {
    pub const POSITION: usize = 0xd0;
    /// The number of its weapon's state, and that of its gun.
    pub const STATE: usize = 0x134;
    pub const IS_PEEKING: usize = 0x6bc;
    pub const CHARGE: usize = 0xd48;
    pub const SAVED: usize = 0xd4c;
    pub const VALUES: usize = 0x58;
    /// Their state of walking, which has functions of its own.
    pub const MOTION: usize = 0x128;
}

thread_local! {
    /// What the game did, in its order.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The weapons of the owner.
    static WEAPONS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    static OBJECTS: RefCell<Option<Objects>> = const { RefCell::new(None) };
    /// The movie of the game's menu and the menu in it.
    static MOVIE: Cell<[Address; 2]> = const { Cell::new([0; 2]) };
    /// The menu while it is there, `VatsMenuObj`.
    static MENU: Cell<Address> = const { Cell::new(0) };
    /// The chance of the attack that the player wanted last.
    static CHANCE: Cell<Option<f32>> = const { Cell::new(None) };
    static IS_CELEBRATING: Cell<bool> = const { Cell::new(false) };
    static ALLOWED: Cell<[u32; 2]> = const { Cell::new([u32::MAX; 2]) };
}

pub fn log(text: impl Into<String>) {
    LOG.with_borrow_mut(|log| log.push(text.into()));
}

pub fn take_log() -> Vec<String> {
    LOG.take()
}

/// Takes lines out of what the game did.
pub fn forget_lines(lines: &[&str]) {
    LOG.with_borrow_mut(|log| log.retain(|line| !lines.contains(&&**line)));
}

/// The chance of the attack that the player has wanted since this was last asked.
pub fn take_chance() -> Option<f32> {
    // It is -1 before it was worked out.
    CHANCE.take().map(|chance| chance.max(0.0))
}

/// What the layer of the menu allows now: actions, and other things.
pub fn allowed() -> [u32; 2] {
    ALLOWED.get()
}

/// The objects that the game sees.
struct Objects {
    player: &'static mut Memory,
    people: Vec<&'static mut Memory>,
    cells: [&'static mut Memory; 2],
    weapon: &'static mut Memory,
    ammo: &'static mut Memory,
    bodies: Vec<Address>,
    /// The parts of models, by whose they are and their names.
    nodes: HashMap<(usize, String), &'static mut Memory>,
    commands: Vec<Address>,
    /// Lists of addresses of commands.
    queue: &'static mut Memory,
}

fn objects<R>(action: impl FnOnce(&mut Objects) -> R) -> R {
    OBJECTS.with_borrow_mut(|objects| action(objects.as_mut().expect("the test has made them")))
}

/// So many that nobody lets go of an object.
const USERS: u32 = 1_000_000;

fn node(who: usize, name: &str) -> Address {
    const TRANSLATION: usize = 0xa0;
    let spot = world(|world| world.spot(who, name));
    objects(|objects| {
        let node = objects.nodes.entry((who, name.to_owned())).or_insert_with(|| kept());
        node.set(8, USERS);
        node.set(TRANSLATION, spot);
        node.address()
    })
}

/// The address is only asked for, and nothing is placed anew.
fn whose_node(address: Address) -> String {
    objects(|objects| {
        let found = objects.nodes.iter().find(|(_, node)| node.address() == address);
        found.map_or("nothing".to_owned(), |((who, name), _)| format!("{} of {who}", name.to_lowercase()))
    })
}

/// Who an address is.
fn whose(address: Address) -> usize {
    objects(|objects| objects.people.iter().position(|person| person.address() == address)).expect("somebody")
}

/// The part with a number, as the menu has it: its kind.
fn kind_at(part: Address) -> Option<u8> {
    const KIND: usize = 0x115;
    (part != 0).then(|| read(part, KIND))
}

/// A text that the game shares.
pub fn text(name: Address) -> String {
    /// Where the game's list of texts has the text, and the one that is the same except for large letters.
    const TEXT: usize = 0x18;
    const SAME: usize = 0x10;
    const IS_SAME: u32 = 1 << 14;
    let entry = if read::<u32>(name, 8) & IS_SAME != 0 { read(name, SAME) } else { name };
    // SAFETY: the game has a text there that ends with 0.
    unsafe { CStr::from_ptr((entry + TEXT) as *const c_char) }.to_str().unwrap().to_owned()
}

mod stand_ins {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }
    pub extern "win64" fn yes() -> bool {
        true
    }
    /// `BSScaleformManager::LoadMovie`
    pub extern "win64" fn load_movie(_: Address, menu: Address) -> bool {
        let [movie, root] = MOVIE.get();
        write(menu, menu::MOVIE, movie);
        write(menu, menu::ROOT_VALUE, read::<[u64; 4]>(root, 0));
        true
    }
    pub unsafe extern "win64" fn play(sound: *const c_char) {
        // SAFETY: the game gives a text.
        log(format!("play {}", unsafe { CStr::from_ptr(sound) }.to_str().unwrap()));
    }
    /// `UIMessageQueue::AddMessage`
    pub extern "win64" fn send(_: Address, name: &Address, kind: u32) {
        log(format!("send {} {kind}", text(*name)));
    }
    pub unsafe extern "win64" fn tell(message: *const c_char) {
        // SAFETY: the game gives a text.
        log(format!("tell {}", unsafe { CStr::from_ptr(message) }.to_str().unwrap()));
    }
    /// `UIMessageQueue::AddMessage<HUDActionPointData>`
    pub extern "win64" fn mark_costs(_: Address, _: Address, _: u32, data: &Address) {
        const LIST: usize = 0x28;
        const COUNT: usize = 0x70;
        let count = read::<u32>(*data, COUNT) as usize;
        let parts: Vec<f32> = (0..count).map(|number| read(*data, LIST + 8 + number * 4)).collect();
        log(format!("costs {parts:?}"));
    }
    pub extern "win64" fn push_mode() {
        log("mode true");
    }
    pub extern "win64" fn pop_mode() {
        log("mode false");
    }
    pub extern "win64" fn push_keys(_: Address, keys: u32) {
        log(format!("keys {keys} true"));
    }
    pub extern "win64" fn pop_keys(_: Address, keys: u32) {
        log(format!("keys {keys} false"));
    }
    pub extern "win64" fn flash() {
        log("flash");
    }
    pub extern "win64" fn keep_meter(meter: u32, is_kept: bool) {
        log(format!("meter {meter} {is_kept}"));
    }
    pub extern "win64" fn show_critical() {
        log("critical");
    }
    pub extern "win64" fn slow_time(_: Address, world: f32, player: f32) {
        log(format!("time {world} {player}"));
    }
    pub extern "win64" fn begin_picture(_: Address, seconds: f32) -> Address {
        log(format!("picture begins {seconds}"));
        let picture = zeros(0x100);
        write(picture, 8, USERS);
        picture
    }
    pub extern "win64" fn end_picture(seconds: f32) {
        log(format!("picture ends {seconds}"));
    }
    pub extern "win64" fn show_way(is_shown: bool) {
        log(format!("way {is_shown}"));
    }
    pub extern "win64" fn show_arms(_: Address, is_shown: bool) {
        log(format!("arms {is_shown}"));
    }
    pub extern "win64" fn hide_body(_: Address, is_hidden: bool, also_shadow: bool) {
        log(format!("body hidden {is_hidden} {also_shadow}"));
    }
    pub extern "win64" fn light_part(_: Address, effect: &Address, _: &Address) {
        let menu = MENU.get();
        let part = (0..read::<u32>(menu, object::PART_COUNT) as usize)
            .find(|part| read::<usize>(menu, object::PARTS + part * object::SIZE_OF_PART + 0x10) == *effect);
        log(format!("glow {part:?}"));
    }
    pub extern "win64" fn light_nothing() {
        log("glow None");
    }
    pub extern "win64" fn measure(_: Address) {
        log("measure");
    }
    /// The constructor of `VatsEffectTarget`.
    pub extern "win64" fn make_glow(this: Address) -> Address {
        write(this, 0, [0_u8; 0xa8]);
        write(this, 0, USERS);
        this
    }
    pub extern "win64" fn make_camera(this: Address) -> Address {
        write(this, 0, [0_u8; 0xc0]);
        this
    }
    /// `VATSCamera::BaseCamera::Update`, `InitCameraRoot`
    pub extern "win64" fn place_camera(this: Address) {
        let view = world(|world| world.view);
        let axes = [view.turn.x_axis, view.turn.y_axis, view.turn.z_axis].map(|axis| axis.extend(0.0));
        write(this, 0, axes);
        write(this, 0x30, view.position.extend(60.0));
    }
    thread_local!(static LOOK: RefCell<String> = const { RefCell::new(String::new()) });
    /// `LookAtCameraState::Activate`
    pub extern "win64" fn look_at(_: Address, data: &[Address; 2]) {
        let [target, part] = *data;
        LOOK.set(if target != 0 { format!("target {}", whose(target)) } else { whose_node(part) });
    }
    /// `ActorLookCameraState::Activate`
    pub extern "win64" fn look_around() {
        LOOK.set("around".to_owned());
    }
    pub extern "win64" fn turn_camera(_: Address, state: Address, seconds: f32) {
        let what = if state == 0 { "nothing".to_owned() } else { LOOK.take() };
        log(format!("look at {what} within {seconds}"));
    }
    pub extern "win64" fn some_state(camera: Address) -> Address {
        camera + 0x90
    }
    pub extern "win64" fn follow(_: Address, follows: bool) {
        log(format!("camera follows {follows}"));
    }
    pub extern "win64" fn show_attacks() {
        log("camera shows attacks");
    }
    pub extern "win64" fn eyes(_: Address, out: &mut Vec3) {
        *out = Vec3::new(0.0, 0.0, 120.0);
    }
    pub extern "win64" fn turn_player() {
        log("turn player");
    }
    pub extern "win64" fn light_target(_: Address, _: Address, target: &Address) {
        log(format!("light {}", whose(*target)));
    }
    pub extern "win64" fn make_light() {
        log("light true");
    }
    pub extern "win64" fn end_light() {
        log("light false");
    }
    pub extern "win64" fn show_target(_: Address, event: &[u32; 2]) {
        let [target, is_there] = *event;
        log(format!("hud target {:?}", (is_there & 0xff != 0 && target != 0).then(|| target - 1)));
    }
    pub extern "win64" fn show_health(_: Address, event: &[u32; 2]) {
        let [percent, is_there] = *event;
        let percent = (is_there & 0xff != 0).then(|| (f32::from_bits(percent) * 100.0).round() / 100.0);
        log(format!("hud health {percent:?}"));
    }
    /// `PlayerCharacter::GetActorDoingPlayerCommand`
    pub extern "win64" fn companion() -> Address {
        objects(|objects| objects.people[0].address())
    }
    pub extern "win64" fn end_command() {
        log("end command");
    }
    pub extern "win64" fn act(_: Address, action: u32) {
        assert_eq!(action, 0x6f, "the action of lowering a weapon");
        log("end sighting");
    }
    pub extern "win64" fn let_go_of_keys() {
        log("calm");
    }

    // The search.
    pub extern "win64" fn search(only_drawn: bool) {
        log(format!("search {only_drawn}"));
        set_candidates();
    }
    pub extern "win64" fn is_waiting() -> bool {
        read::<u32>(CANDIDATE_COUNT, 0) != 0 && world(|world| world.is_waiting)
    }
    pub extern "win64" fn forget_search() {
        set_candidate_count(0);
        log("end search");
    }
    pub extern "win64" fn can_choose() -> bool {
        world(|world| world.can_choose)
    }
    pub extern "win64" fn is_valid(handle: &u32) -> bool {
        world(|world| world.people[*handle as usize - 1].is_valid)
    }

    // People.
    pub extern "win64" fn resolve(handle: &u32, out: &mut Address) -> bool {
        *out = if *handle == 0 { 0 } else { objects(|objects| objects.people[*handle as usize - 1].address()) };
        *out != 0
    }
    pub extern "win64" fn handle(person: Address, out: &mut u32) -> *const u32 {
        *out = whose(person) as u32 + 1;
        out
    }
    pub extern "win64" fn is_hostile(person: Address) -> bool {
        world(|world| world.people[whose(person)].is_hostile)
    }
    pub extern "win64" fn body(person: Address) -> Address {
        if objects(|objects| objects.player.address()) == person {
            thread_local!(static OWN: Address = zeros(0x1000));
            return OWN.with(|own| *own);
        }
        let body = world(|world| world.people[whose(person)].body);
        objects(|objects| objects.bodies[body])
    }
    pub extern "win64" fn is_lost(person: Address, limb: u8) -> bool {
        world(|world| world.people[whose(person)].lost) >> limb & 1 != 0
    }
    pub extern "win64" fn find_node(model: Address, name: &Address) -> Address {
        let who = objects(|objects| {
            let model = objects.nodes.iter().find(|(_, node)| node.address() == model);
            model.expect("the game got it from the test").0.0
        });
        let name = text(*name);
        if world(|world| world.has_node(who, &name)) { node(who, &name) } else { 0 }
    }
    pub extern "win64" fn model(person: Address) -> Address {
        node(whose(person), "")
    }
    pub extern "win64" fn is_dead(person: Address) -> bool {
        world(|world| world.people[whose(person)].is_dead)
    }
    pub extern "win64" fn full_name(person: Address) -> *const c_char {
        const NAMES: [&CStr; PEOPLE] = [c"Anna", c"Bert", c"Carl", c"Dora", c"Emil", c"Mine"];
        NAMES[whose(person)].as_ptr()
    }
    pub extern "win64" fn limb_health(person: Address) -> f32 {
        world(|world| world.people[whose(person)].limb_health)
    }
    pub extern "win64" fn level(person: Address) -> u16 {
        world(|world| world.people[whose(person)].level)
    }
    pub extern "win64" fn middle(person: Address, out: &mut Vec3) {
        *out = world(|world| world.people[whose(person)].middle);
    }
    pub extern "win64" fn has_keyword(part: Address) -> bool {
        world(|world| world.people[whose(part - KEYWORDS)].is_restricted)
    }
    pub extern "win64" fn heading() -> f32 {
        world(|world| world.heading)
    }
    pub extern "win64" fn has_perk(person: Address, perk: Address) -> u8 {
        if perk == INSIGHT {
            return world(|world| u8::from(world.has_insight));
        }
        world(|world| (world.people[whose(person)].immune >> (perk - IMMUNITIES) & 1) as u8)
    }
    /// The value of a target: a resistance, or else its health.
    pub extern "win64" fn value_of(values: Address, value: Address) -> f32 {
        let person = world(|world| world.people[whose(values - VALUES)].clone());
        value
            .checked_sub(VALUES_OF_RESISTANCES)
            .and_then(|kind| person.resistances.get(kind))
            .copied()
            .unwrap_or(person.health[0])
    }
    pub extern "win64" fn full_value_of(values: Address) -> f32 {
        world(|world| world.people[whose(values - VALUES)].health[1])
    }

    // The player.
    /// A value of the player: their perception, the condition of their arms, or action points.
    pub extern "win64" fn points(_: Address, value: Address) -> f32 {
        match value.checked_sub(VALUES_OF_PLAYER) {
            Some(PERCEPTION) => world(|world| world.perception),
            Some(_) => 0.0,
            None => world(|world| world.action_points[0]),
        }
    }
    pub extern "win64" fn most_points() -> f32 {
        world(|world| world.action_points[1])
    }
    pub extern "win64" fn usual_rate() -> f32 {
        100.0
    }
    pub extern "win64" fn set_rate(_: Address, _: Address, rate: f32) {
        log(format!("rate {rate}"));
    }
    pub extern "win64" fn pay(_: Address, _: u32, _: Address, change: f32) {
        log(format!("pay {}", -change));
    }
    pub extern "win64" fn actor_values() -> Address {
        thread_local!(static VALUES: Address = {
            let values = zeros(0x1000);
            (0..0x200).for_each(|place| write(values, place * 8, VALUES_OF_PLAYER + place * 8));
            values
        });
        VALUES.with(|values| *values)
    }
    pub extern "win64" fn place_of_player(player: Address) -> Address {
        player + player::POSITION
    }

    // What the player attacks with.
    pub extern "win64" fn weapon(_: Address, out: &mut [usize; 2]) -> *const [usize; 2] {
        let (has_weapon, owned) = world(|world| (world.weapon.is_some(), world.owned));
        let form = objects(|objects| match owned {
            Some(place) => WEAPONS.with_borrow(|weapons| weapons[place]),
            None if has_weapon => objects.weapon.address(),
            None => 0,
        });
        *out = [form, 0];
        out
    }
    pub extern "win64" fn instance(out: &mut [usize; 2], form: Address) -> *const [usize; 2] {
        *out = [form, 0];
        out
    }
    pub extern "win64" fn copy_instance(out: &mut [usize; 2], other: &[usize; 2]) -> *const [usize; 2] {
        *out = *other;
        out
    }
    pub extern "win64" fn ammo() -> Address {
        if world(|world| world.has_ammo) { objects(|objects| objects.ammo.address()) } else { 0 }
    }
    /// The game asks for this when an attack is planned.
    pub extern "win64" fn bullets() -> u32 {
        let menu = MENU.get();
        let part = read::<u32>(menu, object::PART) as usize;
        CHANCE.set(Some(read(menu, object::PARTS + part * object::SIZE_OF_PART + 0x2c)));
        world(|world| world.bullets)
    }
    pub extern "win64" fn loaded() -> u32 {
        world(|world| world.loaded)
    }
    pub extern "win64" fn cost() -> f32 {
        world(|world| world.cost)
    }
    pub extern "win64" fn reload_cost() -> f32 {
        world(|world| world.reload_cost)
    }
    pub unsafe extern "win64" fn has_long_bursts() -> bool {
        world(|world| world.weapon.is_some_and(|weapon| weapon.has_long_bursts))
    }

    /// Whether somebody uses a piece of furniture.
    pub extern "win64" fn uses_something() -> bool {
        false
    }

    // How well they can hit.
    /// `PartInfo::ProcessOcclusionQueries`
    pub extern "win64" fn look_at_part(part: Address) -> bool {
        const VISIBLE: usize = 0x28;
        const IS_FREE: usize = 0x35;
        let Some(who) = target() else { return false };
        let kind = kind_at(read(part, 0));
        let (visible, is_free) = world(|world| (world.sight(who, kind).0, world.is_free(who, kind)));
        write(part, VISIBLE, visible);
        write(part, IS_FREE, is_free);
        false
    }
    pub extern "win64" fn chance(person: Address, _: Address, part: Address) -> f32 {
        world(|world| world.sight(whose(person), kind_at(part)).1)
    }
    pub extern "win64" fn is_way(_: Address, _: Address, _: Address, _: Address, length: &mut f32) -> bool {
        let way = target().and_then(|who| world(|world| world.people[who].way));
        *length = way.unwrap_or(f32::MAX);
        way.is_some()
    }
    pub extern "win64" fn same(this: Address) -> Address {
        this
    }

    // The screen.
    /// `NiCamera::WorldPtToScreenPt3`: everything is already where the camera sees it.
    pub extern "win64" fn to_screen(_: Address, place: &Vec3, x: &mut f32, y: &mut f32, z: &mut f32) -> bool {
        [*x, *y, *z] = place.to_array();
        true
    }
    /// `NiCamera::WindowPointToRay`
    pub extern "win64" fn to_ray(_: Address, x: i32, y: i32, origin: &mut Vec3, direction: &mut Vec3) -> bool {
        *origin = Vec3::ZERO;
        *direction = world(|world| world.mouse_ray([x, y]));
        true
    }
    /// `Projectile::PickSceneGraph`
    pub extern "win64" fn is_at_mouse(model: Address) -> Address {
        let who = objects(|objects| {
            let model = objects.nodes.iter().find(|(_, node)| node.address() == model);
            model.expect("the game got it from the test").0.0
        });
        if world(|world| world.people[who].is_at_mouse) { model } else { 0 }
    }
    pub extern "win64" fn uses_gamepad() -> bool {
        world(|world| world.uses_gamepad)
    }
    pub extern "win64" fn center() {
        log("center");
    }

    // The plan.
    pub extern "win64" fn queue(_: Address, command: Address) {
        let (action, target) = (read::<u32>(command, 4), read::<u32>(command, 8));
        let (cost, shots, state) =
            (read::<f32>(command, 0x108), read::<u8>(command, 0x120), read::<u8>(command, 0x121));
        log(planned_line(action, target as usize, shots, cost, state & 1 << 7 != 0));
    }
    pub extern "win64" fn take_back() {
        log("plan less");
    }
    pub extern "win64" fn clear_plan() {
        log("plan nothing");
    }
    pub extern "win64" fn foresee(pointer: &Address) -> f32 {
        const DAMAGE: usize = 0x118;
        const STATE: usize = 0x122;
        const IS_CRITICAL: u8 = 2;
        let (factor, state) = (read::<f32>(*pointer, DAMAGE), read::<u8>(*pointer, STATE));
        // The game has one command for all of these, and never takes this back. It only changes what the menu shows.
        write(*pointer, STATE, state & !IS_CRITICAL);
        super::super::world::DAMAGE * factor * if state & IS_CRITICAL != 0 { 2.0 } else { 1.0 }
    }
    pub extern "win64" fn set_first_person(_: Address, is_first: bool) {
        log(format!("first person {is_first}"));
    }
    pub extern "win64" fn set_mode(_: Address, mode: u32) {
        log(format!("vats {mode}"));
    }
    pub extern "win64" fn aim(_: Address, node: &Address) {
        log(format!("aim at {}", whose_node(*node)));
    }
    pub extern "win64" fn can_be_critical(command: Address) -> bool {
        let number = objects(|objects| objects.commands.iter().position(|&other| other == command)).unwrap();
        world(|world| world.queue.iter().any(|waiting| waiting.number == number as u32 && waiting.can_be_critical))
    }
    pub extern "win64" fn has_critical() -> bool {
        world(|world| world.has_critical)
    }
    pub extern "win64" fn use_critical() -> bool {
        log("use critical");
        // Ours comes first, and has used it.
        let (charge, saved) = world(|world| (world.charge, world.saved));
        objects(|objects| {
            objects.player.set(player::CHARGE, charge);
            objects.player.set(player::SAVED, saved);
        });
        true
    }
    pub extern "win64" fn quit() {
        log("quit");
    }
    /// The constructor of what hears of perks.
    pub extern "win64" fn make_news(this: Address) -> Address {
        write(this, 0, [0_u8; 0x38]);
        this
    }
    pub extern "win64" fn load() {
        log("load");
    }
    pub extern "win64" fn tell_celebration(source: Address) {
        // The game tells this also if it is no news.
        let is_celebrating = read::<u8>(source, 8) != 0;
        if IS_CELEBRATING.replace(is_celebrating) != is_celebrating {
            log(format!("celebrates {is_celebrating}"));
        }
    }

    // Layers of input.
    pub extern "win64" fn make_layer(_: Address, layer: Address) -> Address {
        write(layer, 0, zeros(0x10));
        ALLOWED.set([u32::MAX; 2]);
        layer
    }
    pub extern "win64" fn drop_layer() -> u32 {
        ALLOWED.set([u32::MAX; 2]);
        1
    }
    fn allow(kind: usize, what: u32, allows: bool) {
        let mut allowed = ALLOWED.get();
        allowed[kind] = if allows { allowed[kind] | what } else { allowed[kind] & !what };
        ALLOWED.set(allowed);
    }
    pub extern "win64" fn allow_actions(_: Address, _: u32, actions: u32, allows: bool) {
        allow(0, actions, allows);
    }
    pub extern "win64" fn allow_features(_: Address, _: u32, features: u32, allows: bool) {
        allow(1, features, allows);
    }
    pub extern "win64" fn keyword_form() -> Address {
        static FORM: std::sync::OnceLock<Address> = std::sync::OnceLock::new();
        *FORM.get_or_init(|| {
            let form = zeros(0x10);
            write(form, 8, functions(&[(8, yes as *const c_void)]));
            form
        })
    }
}

/// The names of things that only have to be told from each other.
const INSIGHT: Address = 0x30_0000;
const IMMUNITIES: Address = 0x31_0000;
const VALUES_OF_RESISTANCES: Address = 0x32_0000;
const VALUES_OF_PLAYER: Address = 0x33_0000;
/// Where the game's list of actor values has perception.
const PERCEPTION: usize = 0x170;
/// Where somebody has the parts for keywords and for values.
const KEYWORDS: usize = 0x50;
const VALUES: usize = 0x58;

/// A table of virtual functions of which most must not be called.
fn functions(own: &[(usize, *const c_void)]) -> Address {
    extern "win64" fn unexpected() {
        let here = 0usize;
        // SAFETY: what is above on the stack was written by the callers.
        let stack = unsafe { std::slice::from_raw_parts(&raw const here, 64) };
        let callers: Vec<_> = stack.iter().filter(|value| (0x1_4000_1000..0x1_42c0_0000).contains(*value)).collect();
        eprintln!("the game called a virtual function that its stand-in does not have, from one of {callers:x?}");
        std::process::abort();
    }
    let mut functions = [unexpected as *const c_void; 0x140];
    for &(offset, function) in own {
        functions[offset / 8] = function;
    }
    Box::leak(Box::new(functions)).as_ptr().expose_provenance()
}

/// What the tests put into the place of functions of the game.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    super::perks::ASK_PERKS,
    (0x1_4211_0ad0, stand_ins::load_movie as *const c_void),
    (0x1_412b_e320, stand_ins::play as *const c_void),
    (0x1_4204_cb90, stand_ins::send as *const c_void),
    (0x1_40ae_1e90, stand_ins::tell as *const c_void),
    (0x1_40be_0710, stand_ins::mark_costs as *const c_void),
    (0x1_40ae_1ff0, stand_ins::push_mode as *const c_void),
    (0x1_40ae_2030, stand_ins::pop_mode as *const c_void),
    (0x1_41b2_85a0, stand_ins::push_keys as *const c_void),
    (0x1_41b2_8690, stand_ins::pop_keys as *const c_void),
    (0x1_40ae_21d0, stand_ins::flash as *const c_void),
    (0x1_40ae_2a60, stand_ins::keep_meter as *const c_void),
    (0x1_40ae_2c10, stand_ins::show_critical as *const c_void),
    (0x1_40d5_e790, stand_ins::slow_time as *const c_void),
    (0x1_4039_6f60, stand_ins::begin_picture as *const c_void),
    (0x1_4039_6340, stand_ins::nothing as *const c_void),
    (0x1_4039_71f0, stand_ins::end_picture as *const c_void),
    (0x1_4039_6840, stand_ins::nothing as *const c_void),
    (0x1_40bd_4430, stand_ins::show_way as *const c_void),
    (0x1_40d5_d3f0, stand_ins::show_arms as *const c_void),
    (0x1_40d5_e030, stand_ins::hide_body as *const c_void),
    (0x1_40d5_e100, stand_ins::light_part as *const c_void),
    (0x1_40d5_e2c0, stand_ins::light_nothing as *const c_void),
    (0x1_40d5_e1f0, stand_ins::nothing as *const c_void),
    (0x1_40be_6b00, stand_ins::measure as *const c_void),
    (0x1_401e_7d70, stand_ins::make_glow as *const c_void),
    (0x1_401e_7e60, stand_ins::nothing as *const c_void),
    (0x1_401e_7f40, stand_ins::nothing as *const c_void),
    (0x1_401e_7f50, stand_ins::nothing as *const c_void),
    (0x1_401e_82e0, stand_ins::nothing as *const c_void),
    (0x1_4054_f280, stand_ins::nothing as *const c_void),
    (0x1_4083_dff0, stand_ins::make_camera as *const c_void),
    (0x1_4083_e0a0, stand_ins::nothing as *const c_void),
    (0x1_4083_d820, stand_ins::place_camera as *const c_void),
    (0x1_4083_dc80, stand_ins::place_camera as *const c_void),
    (0x1_4083_f390, stand_ins::look_at as *const c_void),
    (0x1_4083_f930, stand_ins::look_around as *const c_void),
    (0x1_4083_ddf0, stand_ins::turn_camera as *const c_void),
    (0x1_4083_e140, stand_ins::some_state as *const c_void),
    (0x1_4083_e170, stand_ins::some_state as *const c_void),
    (0x1_4124_e7f0, stand_ins::nothing as *const c_void),
    (0x1_4124_a090, stand_ins::nothing as *const c_void),
    (0x1_4124_aa30, stand_ins::show_attacks as *const c_void),
    (0x1_4124_9f70, stand_ins::eyes as *const c_void),
    (0x1_40d7_20c0, stand_ins::turn_player as *const c_void),
    (0x1_40d9_82c0, stand_ins::nothing as *const c_void),
    (0x1_40fe_4ed0, stand_ins::light_target as *const c_void),
    (0x1_40fe_4d90, stand_ins::make_light as *const c_void),
    (0x1_40fe_4e60, stand_ins::end_light as *const c_void),
    (0x1_40be_7030, stand_ins::show_target as *const c_void),
    (0x1_40be_7330, stand_ins::show_health as *const c_void),
    (0x1_40eb_5ce0, stand_ins::companion as *const c_void),
    (0x1_40d8_a3b0, stand_ins::end_command as *const c_void),
    (0x1_40e0_4f60, stand_ins::act as *const c_void),
    (0x1_40f4_35a0, stand_ins::nothing as *const c_void),
    (0x1_40f4_3620, stand_ins::let_go_of_keys as *const c_void),
    (0x1_40e0_1170, stand_ins::nothing as *const c_void),
    (0x1_412c_0b80, stand_ins::nothing as *const c_void),
    (0x1_40bd_49e0, stand_ins::search as *const c_void),
    (0x1_40bd_52a0, stand_ins::is_waiting as *const c_void),
    (0x1_40be_5fe0, stand_ins::forget_search as *const c_void),
    (0x1_40bd_5630, stand_ins::can_choose as *const c_void),
    (0x1_40bd_48b0, stand_ins::is_valid as *const c_void),
    (0x1_4000_ab60, stand_ins::resolve as *const c_void),
    (0x1_4000_ac90, stand_ins::resolve as *const c_void),
    (0x1_4002_3870, stand_ins::resolve as *const c_void),
    (0x1_4041_1410, stand_ins::handle as *const c_void),
    (0x1_40d9_1080, stand_ins::is_hostile as *const c_void),
    (0x1_40d6_fdc0, stand_ins::body as *const c_void),
    (0x1_4040_99d0, stand_ins::is_lost as *const c_void),
    (0x1_41c9_3980, stand_ins::find_node as *const c_void),
    (0x1_40d6_fd00, stand_ins::nothing as *const c_void),
    (0x1_4040_b760, stand_ins::full_name as *const c_void),
    (0x1_40d7_a100, stand_ins::limb_health as *const c_void),
    (0x1_40d7_9e90, stand_ins::level as *const c_void),
    (0x1_40bd_4620, stand_ins::middle as *const c_void),
    (0x1_40da_6600, stand_ins::has_perk as *const c_void),
    (0x1_4006_b1f0, stand_ins::actor_values as *const c_void),
    (0x1_40df_7770, stand_ins::nothing as *const c_void),
    (0x1_40d7_04e0, stand_ins::place_of_player as *const c_void),
    (0x1_40df_fd00, stand_ins::weapon as *const c_void),
    (0x1_40df_fd80, stand_ins::weapon as *const c_void),
    (0x1_402f_7b50, stand_ins::instance as *const c_void),
    (0x1_402f_7bf0, stand_ins::copy_instance as *const c_void),
    (0x1_40df_fdd0, stand_ins::nothing as *const c_void),
    (0x1_40db_4ea0, stand_ins::ammo as *const c_void),
    (0x1_4030_d110, stand_ins::bullets as *const c_void),
    (0x1_4030_d220, stand_ins::nothing as *const c_void),
    (0x1_40f4_2fe0, stand_ins::load as *const c_void),
    (0x1_40d8_ea40, stand_ins::loaded as *const c_void),
    (0x1_4069_92c0, stand_ins::cost as *const c_void),
    (0x1_4069_9290, stand_ins::reload_cost as *const c_void),
    (0x1_4034_c870, stand_ins::nothing as *const c_void),
    (0x1_40be_7790, stand_ins::look_at_part as *const c_void),
    (0x1_4066_0e70, stand_ins::chance as *const c_void),
    (0x1_4002_3f90, stand_ins::uses_something as *const c_void),
    (0x1_4081_1690, stand_ins::nothing as *const c_void),
    (0x1_40fe_03a0, stand_ins::yes as *const c_void),
    (0x1_4076_8570, stand_ins::same as *const c_void),
    (0x1_4076_8700, stand_ins::same as *const c_void),
    (0x1_4248_8da0, stand_ins::same as *const c_void),
    (0x1_4248_91c0, stand_ins::nothing as *const c_void),
    (0x1_4248_91f0, stand_ins::same as *const c_void),
    (0x1_4248_d2e0, stand_ins::is_way as *const c_void),
    (0x1_41ba_dab0, stand_ins::to_screen as *const c_void),
    (0x1_41ba_cba0, stand_ins::to_ray as *const c_void),
    (0x1_40fc_ef60, stand_ins::is_at_mouse as *const c_void),
    (0x1_40d3_c6b0, stand_ins::nothing as *const c_void),
    (0x1_41b2_bf40, stand_ins::uses_gamepad as *const c_void),
    (0x1_4211_3b70, stand_ins::center as *const c_void),
    (0x1_4204_43b0, stand_ins::nothing as *const c_void),
    (0x1_4204_2160, stand_ins::nothing as *const c_void),
    (0x1_40fe_2070, stand_ins::queue as *const c_void),
    (0x1_40fe_3f00, stand_ins::take_back as *const c_void),
    (0x1_40fe_3de0, stand_ins::clear_plan as *const c_void),
    (0x1_40fd_ffa0, stand_ins::foresee as *const c_void),
    (0x1_40fe_10c0, stand_ins::set_first_person as *const c_void),
    (0x1_40fe_0780, stand_ins::set_mode as *const c_void),
    (0x1_40fe_0090, stand_ins::aim as *const c_void),
    (0x1_40fe_0300, stand_ins::can_be_critical as *const c_void),
    (0x1_40fe_3fb0, stand_ins::has_critical as *const c_void),
    (0x1_40fe_4080, stand_ins::use_critical as *const c_void),
    (0x1_40fe_20e0, stand_ins::quit as *const c_void),
    (0x1_40fb_e050, stand_ins::nothing as *const c_void),
    (0x1_40fb_fd40, stand_ins::nothing as *const c_void),
    (0x1_402b_fcd0, stand_ins::nothing as *const c_void),
    (0x1_40fd_fa90, stand_ins::nothing as *const c_void),
    (0x1_40a7_7cf0, stand_ins::make_news as *const c_void),
    (0x1_40a7_a9e0, stand_ins::nothing as *const c_void),
    (0x1_40a7_cd40, stand_ins::same as *const c_void),
    (0x1_40be_8220, stand_ins::nothing as *const c_void),
    (0x1_40be_5da0, stand_ins::tell_celebration as *const c_void),
    (0x1_40be_4430, stand_ins::nothing as *const c_void),
    (0x1_41b2_0a70, stand_ins::make_layer as *const c_void),
    (0x1_41b2_2460, stand_ins::drop_layer as *const c_void),
    (0x1_41b2_1ea0, stand_ins::allow_actions as *const c_void),
    (0x1_41b2_1fc0, stand_ins::allow_features as *const c_void),
    (0x1_4043_54a0, stand_ins::nothing as *const c_void),
    (0x1_4043_54d0, stand_ins::nothing as *const c_void),
    (0x1_4034_a970, stand_ins::nothing as *const c_void),
    (0x1_4034_a990, stand_ins::nothing as *const c_void),
    (0x1_4015_2c90, stand_ins::keyword_form as *const c_void),
    (0x1_4014_14d0, stand_ins::same as *const c_void),
    (0x1_405d_12a0, stand_ins::nothing as *const c_void),
    (0x1_405d_3ad0, stand_ins::nothing as *const c_void),
    // What the game frees stays where it is, as the test has some of it.
    (0x1_41b1_11f0, stand_ins::nothing as *const c_void),
    // The functions of the movie, its bar with buttons, and the two that belong to pictures. The test connects them.
    (0x1_4211_00b0, stand_ins::nothing as *const c_void),
    (0x1_4211_0220, stand_ins::nothing as *const c_void),
    (0x1_40b3_26d0, stand_ins::nothing as *const c_void),
    (0x1_40be_0610, stand_ins::nothing as *const c_void),
    // What every menu does with keys, and its time, which goes on here.
    (0x1_4210_f730, stand_ins::nothing as *const c_void),
    (0x1_4210_eed0, stand_ins::nothing as *const c_void),
    (0x1_4210_ed80, stand_ins::nothing as *const c_void),
    (0x1_4210_ef40, stand_ins::nothing as *const c_void),
];

/// The list of all who could be targets, and how many there are.
const CANDIDATES: usize = 0x1_45a6_8fa8;
const CANDIDATE_COUNT: usize = 0x1_45a6_8fb8;
const SIZE_OF_CANDIDATE: usize = 0x20;

fn set_candidate_count(count: u32) {
    write(CANDIDATE_COUNT, 0, count);
}

/// Forgets whom the game has found.
pub fn empty_search() {
    set_candidate_count(0);
}

/// Where the game has somebody.
pub fn address_of(who: usize) -> Address {
    objects(|objects| objects.people[who].address())
}

/// Gives the player a function that says whether they sit or sleep.
pub fn let_player_rest(rests: *const c_void) {
    objects(|objects| objects.player.set(player::MOTION, functions(&[(0xa8, rests)])));
}

/// Gives the game whom its search would find.
pub fn set_candidates() {
    let found = world(|world| world.found.clone());
    thread_local!(static LIST: Address = zeros(SIZE_OF_CANDIDATE * PEOPLE));
    let list = LIST.with(|list| *list);
    for (place, (who, is_seen)) in found.iter().enumerate() {
        let candidate = list + place * SIZE_OF_CANDIDATE;
        write(candidate, 0, [0_u8; SIZE_OF_CANDIDATE]);
        write(candidate, 0, *who as u32 + 1);
        write(candidate, 8, u64::MAX);
        write(candidate, 0x1c, *is_seen);
    }
    write(CANDIDATES, 0, list);
    write(CANDIDATES, 8, PEOPLE as u32);
    set_candidate_count(found.len() as u32);
}

/// Who is the target of the game's menu.
fn target() -> Option<usize> {
    let menu = MENU.get();
    let place = read::<u32>(menu, object::TARGET);
    (place < read::<u32>(menu, 0x248)).then(|| {
        let order: u32 = read(read::<usize>(menu, 0x238), place as usize * 8);
        whose(read(read::<usize>(menu, 0x220), order as usize * 8))
    })
}

/// Makes all objects of the game, and puts them where it looks for them.
pub fn prepare(game: &Game) {
    const PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    const CAMERA: usize = 0x1_458c_eb28;
    const VATS: usize = 0x1_458e_2a30;
    const WORLD_ROOT: usize = 0x1_45aa_4358;
    const CURSOR: usize = 0x1_45a6_7210;
    const INSIGHT_PERK: usize = 0x1_459d_c4e8;
    /// Singletons that only have to be there: of the model that menus are on, of the interface and its messages, of input and controls, of everybody near,
    /// favorites, the Pip-Boy, ways, pairs, tasks, and of news about targets and their health.
    const OTHERS: [usize; 16] = [
        0x1_45a6_00f0,
        0x1_458d_0898,
        0x1_458d_0ac8,
        0x1_458d_0780,
        0x1_459d_a210,
        0x1_459d_a218,
        0x1_458c_ee98,
        0x1_45a5_fc90,
        0x1_459d_9dd0,
        0x1_458c_d038,
        0x1_458c_eb18,
        0x1_459d_7608,
        0x1_45ac_64f0,
        0x1_45a6_4320,
        0x1_45a6_4348,
        0x1_45a6_5380,
    ];

    let yes = stand_ins::yes as *const c_void;
    let nothing = stand_ins::nothing as *const c_void;
    let player = kept();
    player.set(0, functions(&[(0x470, yes), (0x638, stand_ins::heading as *const c_void)]));
    let values = [
        (0x8, stand_ins::points as *const c_void),
        (0x10, stand_ins::most_points as *const c_void),
        (0x18, stand_ins::usual_rate as *const c_void),
        (0x20, stand_ins::set_rate as *const c_void),
        (0x30, stand_ins::pay as *const c_void),
    ];
    player.set(player::VALUES, functions(&values));
    player.set(player::MOTION, functions(&[(0x128, nothing)]));

    let of_people = functions(&[
        (0x460, stand_ins::model as *const c_void),
        (0x590, stand_ins::model as *const c_void),
        (0x600, stand_ins::is_dead as *const c_void),
    ]);
    let of_values =
        functions(&[(0x8, stand_ins::value_of as *const c_void), (0x10, stand_ins::full_value_of as *const c_void)]);
    let of_keywords = functions(&[(0x8, stand_ins::has_keyword as *const c_void)]);
    let people = (0..PEOPLE).map(|who| {
        let person = kept();
        person.set(0, of_people);
        person.set(0x1a, if who == THING { 0x2d_u8 } else { 0x41 });
        person.set(KEYWORDS, of_keywords);
        person.set(VALUES, of_values);
        person
    });
    let cells = [0, 8].map(|state: u8| {
        let cell = kept();
        cell.set(0x44, state);
        cell
    });
    let (weapon, ammo, queue) = (kept(), kept(), kept());
    weapon.set(0, functions(&[]));
    weapon.set(KEYWORDS_OF_WEAPON, functions(&[(8, stand_ins::has_long_bursts as *const c_void)]));
    let objects = Objects {
        player,
        people: people.collect(),
        cells,
        weapon,
        ammo,
        bodies: bodies_of_game(game),
        nodes: HashMap::new(),
        commands: (0..16).map(|_| zeros(0x130)).collect(),
        queue,
    };
    for place in PLAYER {
        write(place, 0, objects.player.address());
    }
    for place in OTHERS {
        write(place, 0, zeros(0x1000));
    }
    let camera = zeros(0x1000);
    write(camera, 0, functions(&[(0x10, stand_ins::follow as *const c_void)]));
    write(CAMERA, 0, camera);
    let vats = zeros(0x1000);
    write(vats, 0x28, objects.queue.address());
    write(VATS, 0, vats);
    // The root of the world has one child, and the camera.
    let [root, children, child] = [(); 3].map(|()| zeros(0x1000));
    write(child, 8, USERS);
    write(children, 0, child);
    write(root, 0x128, children);
    write(root, 0x132, 1_u16);
    write(root, 0x140, zeros(0x1000));
    write(WORLD_ROOT, 0, root);
    write(CURSOR, 0, zeros(0x1000));
    write(INSIGHT_PERK, 0, INSIGHT);
    OBJECTS.set(Some(objects));
    for kind in 0..RESISTANCES {
        let perk = zeros(0x30);
        write(perk, 0x20, IMMUNITIES + kind);
        write(TABLE_OF_RESISTANCES, kind * 0x18, [VALUES_OF_RESISTANCES + kind, perk]);
    }
}

/// Lets the game read the weapons of the owner. That needs its own functions.
pub fn read_weapons(game: &Game) {
    if WEAPONS.with_borrow(Vec::is_empty) {
        WEAPONS.set(weapons().iter().map(|made| GameWeapon::read(game, made.form).form).collect());
    }
}

/// What the game's own functions take the place of, in a test with the weapons of the owner: what an attack and loading
/// cost, and the chance to hit.
pub const RULES: [Address; 3] = [0x1_4069_92c0, 0x1_4069_9290, 0x1_4066_0e70];

/// Where a weapon has the part that knows its keywords.
const KEYWORDS_OF_WEAPON: usize = 0x158;
/// The game's list of resistances, with the actor value of each, the perk against it, and its number in movies.
const TABLE_OF_RESISTANCES: usize = 0x1_45a6_6bf0;

/// The numbers by which movies know the kinds of resistances.
pub fn kinds_of_resistances() -> [u32; RESISTANCES] {
    std::array::from_fn(|kind| read(TABLE_OF_RESISTANCES, kind * 0x18 + 0x10))
}

/// Lets the game see what the world is like now.
pub fn show_world() {
    const SCREEN: usize = 0x1_4654_1f68;
    const CURSOR: usize = 0x1_45a6_7210;
    const TIME_FACTOR: usize = 0x1_4384_57d0;
    const VATS: usize = 0x1_458e_2a30;
    /// Something that the player holds or not, by its lowest bits, and what they do with a gun.
    const WEAPON_IS_DRAWN: u32 = 3 << 1;
    const SIGHTED: u32 = 6 << 14;

    let world = world(|world| world.clone());
    objects(|objects| {
        for (person, somebody) in objects.people.iter_mut().zip(&world.people) {
            person.set(player::POSITION, somebody.position);
            person.set(0xb8, objects.cells[usize::from(somebody.is_attached)].address());
            person.set(0x28, USERS);
        }
        let player = &mut objects.player;
        player.set(player::POSITION, world.player);
        player.set(0x28, USERS);
        player.set(player::STATE, WEAPON_IS_DRAWN | if world.is_sighted { SIGHTED } else { 0 });
        player.set(player::IS_PEEKING, u32::from(world.peeks));
        player.set(player::CHARGE, world.charge);
        player.set(player::SAVED, world.saved);
        if let Some(weapon) = world.weapon {
            objects.weapon.set(0x2a8, weapon.flags);
            objects.weapon.set(0x2cf, weapon.kind.expect("the test gives it one") as u8);
            objects.weapon.set(0x2c8, weapon.capacity);
        }
        for (place, waiting) in world.queue.iter().enumerate() {
            let command = objects.commands[waiting.number as usize];
            write(command, 0, USERS);
            write(command, 4, super::world::action_number(waiting.action));
            write(command, 8, waiting.target as u32 + 1);
            write(command, 0x121, u8::from(waiting.costs_charge) << 6);
            write(command, 0x122, u8::from(waiting.is_critical) << 1);
            objects.queue.set(place * 8, command);
        }
        write(read::<Address>(VATS, 0), 0x38, world.queue.len() as u32);
    });
    for (who, _) in world.people.iter().enumerate() {
        node(who, "");
    }
    let names: Vec<_> = objects(|objects| objects.nodes.keys().cloned().collect());
    for (who, name) in names {
        node(who, &name);
    }
    let [width, height] = world.screen;
    write(SCREEN, 0, [width, height, width, height]);
    write(read::<Address>(CURSOR, 0), 0x24, world.mouse);
    write(TIME_FACTOR, 0, world.time_factor);
}

/// Whether the player can use a stimpak now.
pub fn allows_stimpaks() -> bool {
    const FAVORITES: usize = 0x1_45a5_fc90;
    read::<u8>(read::<Address>(FAVORITES, 0), 0x2c8) != 0
}

/// Whether the glow was made brighter since this was last asked.
pub fn take_burst() -> bool {
    const BURST: usize = 0x1_458d_f584;
    let burst = read::<f32>(BURST, 0);
    write(BURST, 0, 0.0_f32);
    burst != 0.0
}

/// The sound for a critical hit that is ready is heard once.
const ANNOUNCES_CRITICAL: usize = 0x1_4378_2bc8;

/// The game's menu.
pub struct Theirs<'g> {
    pub game: &'g Game,
    /// `VATSMenu`
    menu: Address,
    /// `VatsMenuObj`
    pub object: Address,
}

impl<'g> Theirs<'g> {
    /// Makes the menu in a movie, whose address and menu these are.
    pub fn new(game: &'g Game, movie: Address, root: &Raw) -> Self {
        MOVIE.set([movie, ptr_of(root)]);
        write(ANNOUNCES_CRITICAL, 0, true);
        let menu = zeros(0x100);
        call!(game, 0x1_40bd_3a50, fn(Address, Address) -> Address, menu, 0);
        let object = read(menu, menu::OBJECT);
        MENU.set(object);
        Self { game, menu, object }
    }

    pub fn show(&self, looks_around: bool) -> u32 {
        /// What the message has if the player looks around first.
        const LOOKS_AROUND: u32 = 4;
        let data = zeros(0x40);
        write(data, 0x28, LOOKS_AROUND);
        self.receive(1, if looks_around { data } else { 0 })
    }

    /// Gives it a message of a kind, and says what it answers.
    pub fn receive(&self, kind: u32, data: Address) -> u32 {
        extern "win64" fn data_of(message: Address) -> Address {
            read(message, 0x20)
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of; 3];
        let message = zeros(0x28);
        write(message, 0, TABLE.as_ptr());
        write(message, 0x10, kind);
        write(message, 0x20, data);
        call!(self.game, 0x1_40bd_3fe0, fn(Address, Address) -> u32, self.menu, message)
    }

    /// A key that the movie is about to get.
    pub fn press_key(&self, code: u32) {
        let (key, data) = (zeros(0x10), zeros(0x20));
        write(key, 0, 5_u32);
        write(key, 8, code);
        write(data, 0x18, key);
        self.receive(5, data);
    }

    pub fn advance(&self, seconds: f32) {
        call!(self.game, 0x1_40bd_4250, fn(Address, f32, u32), self.menu, seconds, 0);
    }

    pub fn display(&self) {
        call!(self.game, 0x1_40bd_4290, fn(Address), self.menu);
    }

    fn event(&self, name: &CStr, allowed: bool) -> Address {
        extern "win64" fn allowed_name(event: Address) -> Address {
            event + 0x30
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 4] = [allowed_name; 4];
        let event = zeros(0x60);
        write(event, 0, TABLE.as_ptr());
        for (place, name) in [(0x28, name), (0x30, if allowed { name } else { c"" })] {
            call!(self.game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, event + place, name.as_ptr());
        }
        event
    }

    fn handle(&self, event: Address, how: impl Fn(Address)) {
        if call!(self.game, 0x1_40bd_3d30, fn(Address, Address) -> bool, self.menu + 0x10, event) {
            how(event);
        }
    }

    pub fn act(&self, name: &CStr, [value, held]: [f32; 2], allowed: bool) {
        let event = self.event(name, allowed);
        write(event, 0x38, [value, held]);
        self.handle(event, |event| call!(self.game, 0x1_40bd_3d50, fn(Address, Address), self.menu + 0x10, event));
    }

    pub fn push(&self, name: &CStr, position: [f32; 2], seconds: f32) {
        const REAL_SECONDS: usize = 0x1_45b5_b6d4;
        write(REAL_SECONDS, 0, seconds);
        let event = self.event(name, true);
        write(event, 0x10, 3_u32);
        write(event, 0x38, position);
        self.handle(event, |event| call!(self.game, 0x1_40bd_3e80, fn(Address, Address), self.menu + 0x10, event));
    }

    pub fn point(&self, place: [i32; 2]) {
        let event = self.event(c"Cursor", true);
        write(event, 0x10, 2_u32);
        write(event, 0x38, place);
        self.handle(event, |event| call!(self.game, 0x1_40bd_3e60, fn(Address, Address), self.menu + 0x10, event));
    }

    /// The menu that stops the game opens or closes.
    pub fn cover(&self, is_covered: bool) {
        // Whether the plan is carried out is known to V.A.T.S. itself.
        const VATS: usize = 0x1_458e_2a30;
        write(read::<Address>(VATS, 0), 0x40, u32::from(self.state() == SHOWING));
        let event = zeros(0x10);
        call!(self.game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, event, c"PauseMenu".as_ptr());
        write(event, 8, is_covered);
        call!(self.game, 0x1_40bd_3ea0, fn(Address, Address) -> u32, self.menu + 0xe0, event);
    }

    /// The player throws something, or a stimpak is gone. The game only listens in some states.
    pub fn use_up(&self, is_thrown: bool) {
        const GRENADE: u8 = 10;
        if !(2..=4).contains(&self.state()) {
            return;
        }
        let player = objects(|objects| objects.player.address());
        if is_thrown {
            let weapon = zeros(0x300);
            write(weapon, 0x2cf, GRENADE);
            let [object, event] = [(); 2].map(|()| zeros(0x10));
            write(object, 0, weapon);
            write(event, 0, [object, player]);
            call!(self.game, 0x1_40bd_9a20, fn(Address, Address) -> u32, self.object, event);
        } else {
            // It was the player's, and nobody has it now.
            call!(self.game, 0x1_40bd_9ab0, fn(Address, Address) -> u32, self.object, zeros(0x20));
        }
    }

    pub fn celebrate(&self, celebration: Celebration) {
        let news = self.object + object::CELEBRATION;
        write(news, 0x18, [celebration == Celebration::Critical, celebration == Celebration::FourLeafClover]);
        write(news, 0x20, true);
        write(news, 0x28, true);
    }

    /// The movie says that such a picture is over.
    pub fn end_celebration(&self) {
        call!(self.game, 0x1_40bd_a190, fn(Address), self.object);
    }

    pub fn state(&self) -> u32 {
        read(self.object, object::STATE)
    }

    pub fn flags(&self) -> u32 {
        read(self.menu, 0x58)
    }

    /// Who is in focus of the picture.
    pub fn focus(&self) -> Option<usize> {
        let picture: Address = read(self.object, object::PICTURE);
        let model = if picture == 0 { 0 } else { read::<Address>(picture, 0x18) };
        objects(|objects| objects.nodes.iter().find(|(_, node)| node.address() == model).map(|((who, _), _)| *who))
    }

    /// What the menu answers when its movie calls it.
    pub fn call(&self, movie: &mut Running, function: usize, arguments: &[Value]) {
        let arguments: Vec<Raw> = arguments.iter().map(|argument| movie.raw(argument)).collect();
        let about = zeros(0x38);
        write(about, 0x20, arguments.as_ptr());
        write(about, 0x28, arguments.len() as u32);
        write(about, 0x30, function);
        call!(self.game, 0x1_40bd_5de0, fn(Address, Address), self.object + object::HANDLER, about);
    }

    /// Lets the game throw it away.
    pub fn close(self) {
        write(self.menu, menu::ROOT_VALUE + 8, 0_u32);
        call!(self.game, 0x1_40bd_3be0, fn(Address), self.menu);
        MENU.set(0);
        IS_CELEBRATING.set(false);
    }
}

/// The number of the state in which the plan is carried out.
pub const SHOWING: u32 = 5;

fn ptr_of(root: &Raw) -> Address {
    std::ptr::from_ref(root).expose_provenance()
}

/// Answers the movie of the game's menu. `movie` is the one that calls.
pub struct Answers<'a, 'g> {
    pub theirs: &'a Theirs<'g>,
    pub movie: *mut Running,
}

/// The functions that the game gives the movie, in the order of its numbers.
pub const FUNCTIONS: [&str; 8] = [
    "SelectPart",
    "onCancel",
    "QueueAction",
    "StartPlayback",
    "CycleBodyPart",
    "CycleTarget",
    "ExecuteCritical",
    "CancelPlayback",
];
/// The one that the game gives both pictures for critical hits.
pub const CELEBRATED: &str = "OnCritAnimationComplete";

impl Calls for Answers<'_, '_> {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        // SAFETY: this is the movie that calls, which waits for the answer.
        let movie = unsafe { &mut *self.movie };
        if function == CELEBRATED {
            self.theirs.end_celebration();
        } else if let Some(number) = FUNCTIONS.iter().position(|name| *name == function) {
            self.theirs.call(movie, number, arguments);
        }
        Value::Undefined
    }
}
